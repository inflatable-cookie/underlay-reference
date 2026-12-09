//! Application config: Underlay's canonical schema plus the `[acme_api]` table.
//!
//! `underlay_config::ConfigLoader` owns the file stack, environment overrides
//! and deployed-safety checks (Underlay contract 031). This module declares
//! only what Acme adds to it. Nothing in the app reads the environment itself.

use serde::Deserialize;
use underlay_config::{
    AppSection, ConfigLoader, ConfigReport, Context, EnvKey, Loaded, Report, Secret, Service,
};

pub use underlay_config::{EmailSection, Environment};

/// The loaded, validated config every Acme process starts from.
pub type AppConfig = Loaded<AcmeSection>;

/// Shared services the HTTP API uses; each adds its deployed checks.
pub const API_SERVICES: &[Service] = &[
    Service::Postgres,
    Service::Web,
    Service::Auth,
    Service::Email,
    Service::S3,
];

/// Shared services the job worker uses.
pub const JOBS_SERVICES: &[Service] = &[Service::Postgres, Service::S3];

/// Shared services the database tools use.
pub const DB_TOOL_SERVICES: &[Service] = &[Service::Postgres];

/// `[acme_api]`: the settings Underlay's shared tables do not cover.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AcmeSection {
    pub rate_limit: RateLimitSection,
}

/// `[acme_api.rate_limit]`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RateLimitSection {
    pub backend: RateLimitBackend,
    /// Environment only when deployed: `REDIS_URL`.
    pub redis_url: Option<Secret>,
}

/// `acme_api.rate_limit.backend`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RateLimitBackend {
    /// Single instance only.
    #[default]
    #[serde(alias = "in_memory", alias = "in-memory", alias = "inmemory")]
    Memory,
    Redis,
}

impl AppSection for AcmeSection {
    const NAMESPACE: &'static str = "acme_api";

    fn env_keys() -> &'static [EnvKey] {
        const {
            &[
                EnvKey::string("RATE_LIMIT_BACKEND").binds("acme_api.rate_limit.backend"),
                EnvKey::secret("REDIS_URL").binds("acme_api.rate_limit.redis_url"),
                EnvKey::alias("ACME_DATABASE_URL", "DATABASE_URL"),
            ]
        }
    }

    fn validate(&self, cx: &Context<'_>, report: &mut Report) {
        if cx.requires(Service::Web) {
            let urls = &cx.shared().app.urls;
            match &urls.api_version {
                None => report.error("app.urls.api_version", "required"),
                Some(version) if !urls.supported_versions.contains(version) => report.error(
                    "app.urls.supported_versions",
                    "must include app.urls.api_version",
                ),
                Some(_) => {}
            }
        }
        if cx.requires(Service::Auth)
            && cx.env().is_deployed()
            && self.rate_limit.backend == RateLimitBackend::Redis
            && self.rate_limit.redis_url.is_none()
        {
            report.error("REDIS_URL", "required for the redis rate limit backend");
        }
    }
}

/// The loader every Acme process uses, so they agree on the legacy
/// `ACME_ENV` name for `ENVIRONMENT`.
pub fn config_loader() -> ConfigLoader {
    ConfigLoader::new().legacy_environment_var("ACME_ENV")
}

/// Load and validate the config for a process using `services`.
pub fn load_config(services: &[Service]) -> Result<AppConfig, ConfigReport> {
    config_loader().require(services).load()
}

/// Emit a startup snapshot of the effective config, without secret values.
pub fn log_effective_config(config: &AppConfig) {
    let shared = &config.shared;
    tracing::info!(
        environment = %config.env_name,
        tier = %config.env,
        host = %shared.server.host,
        port = shared.server.port,
        log_level = %shared.logging.level,
        db_configured = shared.services.postgres.url.is_some(),
        cors_origins = shared.web.cors.allowed_origins.len(),
        cookie_secure = shared.web.cookies.secure,
        csrf_protection = shared.web.cookies.csrf_protection,
        email_adapter = ?shared.services.email.adapter,
        blob_bucket = shared.services.s3.bucket.as_deref().unwrap_or("(none)"),
        rate_limit_backend = ?config.app.rate_limit.backend,
        "effective configuration loaded"
    );
    // Deployed environments refuse both; local-dev only says so.
    if !shared.web.cookies.secure {
        tracing::warn!("web.cookies.secure=false: auth cookies may be sent over plaintext HTTP");
    }
    if !shared.web.cookies.csrf_protection {
        tracing::warn!("web.cookies.csrf_protection=false: cookie mutations are unprotected");
    }
}

#[cfg(test)]
#[path = "tests/config_tests.rs"]
mod tests;
