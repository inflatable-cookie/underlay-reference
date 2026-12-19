//! Acme HTTP API entrypoint.

use acme_db::{create_pool, run_dev_seeds, run_migrations, DbConfig};
use acme_infra::{
    create_blob_adapter, create_email_manager, create_template_engine, load_config,
    log_effective_config, EmailBranding, API_SERVICES,
};
use std::sync::Arc;
use tracing::info;

// Routes and state from the library crate
use acme_api::config::AcmeConfig;
use acme_api::routes;
use acme_api::state::{AppState, DB_POOL};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Load config first. It reports every problem at once, including each
    // unsafe setting in a deployed environment.
    let app_config = load_config(API_SERVICES)?;
    let shared = &app_config.shared;

    // Initialize tracing with environment-appropriate format
    acme_infra::init_tracing(&app_config);
    log_effective_config(&app_config);

    let db_config = DbConfig::from_section(&shared.services.postgres)?;
    let db_url = db_config.database_url().to_owned();
    let pool = create_pool(&db_config).await?;
    run_migrations(&pool).await?;

    // Run dev seeds only in local dev/test environments against local
    // databases. Dev seeds contain well-known credentials and must never
    // reach a deployed instance.
    let seed_allowed = app_config.env.is_local_dev() && underlay_db::is_local_database_url(&db_url);

    if seed_allowed {
        if let Err(err) = run_dev_seeds(&pool).await {
            tracing::error!(%err, "failed to run dev seed SQL");
        }
    }

    // Initialize auth service from the already-resolved config authority. It
    // must not reload the config stack: a second load could disagree with the
    // posture this binary already validated.
    let local_auth = match acme_auth::AcmeLocalAuthService::from_config(pool.clone(), &app_config) {
        Ok(service) => Arc::new(service),
        Err(err) => {
            tracing::error!(code = err.code(), message = %err.message(), "failed to configure local auth");
            tracing::error!("set AUTH_JWT_PRIVATE_KEY/AUTH_JWT_PUBLIC_KEY env vars");
            std::process::exit(1);
        }
    };

    let auth_provider: Arc<dyn underlay_auth::AuthProvider> =
        Arc::new(acme_auth::AcmeLocalAuthProvider::new(local_auth.clone()));

    // Auth cookies come from `[web.cookies]`; the refresh cookie lives as long
    // as the refresh token it carries.
    let cookie_config =
        underlay_http::AuthCookieConfig::from_section(&shared.web.cookies, &shared.auth)?;

    let email = &shared.services.email;
    let email_manager = Arc::new(
        create_email_manager(email)
            .await
            .map_err(|e| anyhow::anyhow!("failed to create email manager: {}", e))?,
    );

    // Load email templates from disk
    let email_templates = Arc::new(
        create_template_engine(email)
            .map_err(|e| anyhow::anyhow!("failed to load email templates: {}", e))?,
    );
    let email_branding = EmailBranding::from(email);

    // Initialize email TOTP service
    let email_totp = Arc::new(acme_auth::EmailTotpService::new(
        pool.clone(),
        email_manager.clone(),
        email_templates.clone(),
        email_branding.clone(),
    ));

    let blob_adapter = create_blob_adapter(&app_config).await?;

    // Create job repository for enqueueing jobs
    let job_repository = Some(Arc::new(underlay_jobs::postgres::JobRepository::new(
        pool.clone(),
    )));

    // Application config - use defaults, override as needed
    let config = AcmeConfig::default();

    // Declare the proxy topology that resolves the client IP. This is the one
    // trust boundary: `RequestContext` honours a forwarding header only
    // because this says a trusted proxy sets it. The default
    // (`server.trusted_proxy = "none"`) trusts nothing and uses the socket peer.
    let trusted_proxy = underlay_http::TrustedProxyConfig::from_section(&shared.server);
    tracing::info!(?trusted_proxy, "client IP trust boundary resolved");

    let state = AppState {
        pool: pool.clone(),
        local_auth,
        auth_provider,
        cookie_config,
        email_manager,
        email_templates,
        email_totp,
        email_branding,
        blob_adapter,
        job_repository,
        config,
    };

    // Set global DB pool for middleware
    if DB_POOL.set(pool.clone()).is_err() {
        tracing::warn!("DB pool already initialised for DB_POOL");
    }

    // Configure error logging middleware
    let error_logging_config = underlay_http::ErrorLoggingConfig::new(pool.clone())
        .with_source("acme-api")
        .with_client_errors(true)
        .with_server_errors(true);

    // Policy layers (version, CSRF, CORS) go on through the shared builder
    // so CORS sits outside the checks that reject requests — a rejection
    // without CORS headers is unreadable to the browser app. The layers
    // below only observe or annotate (proxy trust, error logging, tracing,
    // request ids) and never reject, so they stay outside CORS.
    let app = routes::apply_policy_layers(
        routes::build_router_for_environment(app_config.env).with_state(state.clone()),
        app_config.env,
        &shared.web.cors.allowed_origins,
        routes::CsrfState::new(
            shared.web.cookies.csrf_protection,
            state.cookie_config.clone(),
        ),
        routes::ApiVersionState::from_urls(&shared.app.urls),
    )
    .layer(axum::Extension(trusted_proxy))
    .layer(axum::middleware::from_fn_with_state(
        error_logging_config,
        underlay_http::error_logging_middleware,
    ))
    .layer(underlay_http::observability::trace_layer())
    .layer(underlay_http::observability::request_id_layer());

    let addr = underlay_http::HttpServerConfig::from_section(&shared.server, &shared.app.urls)?
        .socket_addr();
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    info!(%addr, "api listening");

    // Serve with connection info so underlay's IP resolution has a socket-peer
    // fallback when no trusted forwarding header is present.
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await?;
    Ok(())
}

async fn shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal as unix_signal, SignalKind};

        let mut sigint =
            unix_signal(SignalKind::interrupt()).expect("failed to install SIGINT handler");
        let mut sigterm =
            unix_signal(SignalKind::terminate()).expect("failed to install SIGTERM handler");

        tokio::select! {
            _ = sigint.recv() => {
                tracing::info!("received SIGINT; starting graceful shutdown");
            }
            _ = sigterm.recv() => {
                tracing::info!("received SIGTERM; starting graceful shutdown");
            }
        }
    }

    #[cfg(not(unix))]
    {
        tokio::signal::ctrl_c()
            .await
            .expect("failed to install Ctrl+C handler");
        tracing::info!("received Ctrl+C; starting graceful shutdown");
    }
}
