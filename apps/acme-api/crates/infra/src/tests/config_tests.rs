//! Acme's side of the config contract: the committed stack loads, the
//! `[acme_api]` table is validated, and unsafe deployed settings are refused.
//!
//! Every load uses `env_source`, so no test reads or mutates the process
//! environment.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use underlay_config::{assert_env_keys_declared, AppSection};

use super::*;

const COMMITTED_CONFIG: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../../config");

const SECRETS: &[(&str, &str)] = &[
    ("DATABASE_URL", "postgres://app@db.internal/acme"),
    ("AUTH_JWT_PRIVATE_KEY", "test-private-key"),
    ("AUTH_JWT_PUBLIC_KEY", "test-public-key"),
    ("ENCRYPTION_KEY", "test-encryption-key"),
];

/// A production overlay that passes every deployed check.
const SAFE_PRODUCTION: &str = r#"
[app.urls]
api_base_url = "https://api.acme.example"
front_url = "https://acme.example"
admin_url = "https://admin.acme.example"

[web.cors]
allowed_origins = ["https://acme.example", "https://admin.acme.example"]

[web.cookies]
secure = true

[services.email]
adapter = "smtp"
smtp_host = "smtp.acme.example"
smtp_tls = "required"
app_url = "https://admin.acme.example"

[services.s3]
bucket = "acme-media"

[auth]
webauthn_rp_id = "admin.acme.example"
webauthn_rp_origins = ["https://admin.acme.example"]
"#;

fn load(
    dir: &Path,
    environment: &str,
    extra: &[(&str, &str)],
) -> Result<AppConfig, underlay_config::ConfigReport> {
    let mut vars = vec![("ENVIRONMENT", environment)];
    vars.extend_from_slice(extra);
    config_loader()
        .config_dir(dir)
        .require(API_SERVICES)
        .env_source(vars)
        .load()
}

/// A scratch config directory: the committed `default.toml` plus overlays.
struct ScratchConfig(PathBuf);

impl ScratchConfig {
    fn new(overlay: Option<&str>) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "acme-config-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).expect("create scratch config dir");
        std::fs::copy(
            Path::new(COMMITTED_CONFIG).join("default.toml"),
            dir.join("default.toml"),
        )
        .expect("copy default.toml");
        if let Some(overlay) = overlay {
            std::fs::write(dir.join("production.toml"), overlay).expect("write overlay");
        }
        Self(dir)
    }

    fn production(&self) -> Result<AppConfig, underlay_config::ConfigReport> {
        load(&self.0, "production", SECRETS)
    }
}

impl Drop for ScratchConfig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn env_authority_declares_every_app_key() {
    assert_env_keys_declared(
        Path::new(COMMITTED_CONFIG).join("env.toml"),
        AcmeSection::env_keys(),
    );
}

#[test]
fn committed_stack_loads_in_each_development_environment() {
    for environment in ["local", "effigy", "test"] {
        let config = load(Path::new(COMMITTED_CONFIG), environment, &[])
            .unwrap_or_else(|report| panic!("{environment}: {report}"));
        assert_eq!(config.app.rate_limit.backend, RateLimitBackend::Memory);
    }
}

#[test]
fn legacy_names_still_select_the_environment_and_database() {
    let config = config_loader()
        .config_dir(COMMITTED_CONFIG)
        .require(DB_TOOL_SERVICES)
        .env_source([
            ("ACME_ENV", "test"),
            ("ACME_DATABASE_URL", "postgres://legacy@localhost/acme"),
        ])
        .load::<AcmeSection>()
        .expect("legacy names should load");
    assert_eq!(config.env, Environment::Test);
    assert_eq!(
        config
            .shared
            .services
            .postgres
            .url
            .as_ref()
            .map(|url| url.expose()),
        Some("postgres://legacy@localhost/acme")
    );
}

#[test]
fn production_without_an_overlay_is_refused() {
    let report = ScratchConfig::new(None)
        .production()
        .expect_err("a deployed environment needs its overlay");
    assert!(report.to_string().contains("production.toml"), "{report}");
}

#[test]
fn a_safe_production_overlay_loads() {
    ScratchConfig::new(Some(SAFE_PRODUCTION))
        .production()
        .unwrap_or_else(|report| panic!("{report}"));
}

#[test]
fn each_unsafe_production_setting_is_refused() {
    for (from, to, subject) in [
        (
            r#"adapter = "smtp""#,
            r#"adapter = "noop""#,
            "services.email.adapter",
        ),
        ("smtp.acme.example", "127.0.0.1", "services.email.smtp_host"),
        (
            r#"["https://acme.example", "https://admin.acme.example"]"#,
            r#"["*"]"#,
            "web.cors.allowed_origins[0]",
        ),
        ("secure = true", "secure = false", "web.cookies.secure"),
        (
            "secure = true",
            "secure = true\ncsrf_protection = false",
            "web.cookies.csrf_protection",
        ),
        (
            "[auth]",
            "[auth]\njwt_private_key = \"in-a-file\"",
            "jwt_private_key",
        ),
    ] {
        let overlay = SAFE_PRODUCTION.replacen(from, to, 1);
        let report = ScratchConfig::new(Some(&overlay))
            .production()
            .expect_err(subject);
        assert!(report.to_string().contains(subject), "{subject}: {report}");
    }
}

#[test]
fn deployed_redis_rate_limiting_needs_a_url() {
    let overlay = format!("{SAFE_PRODUCTION}\n[acme_api.rate_limit]\nbackend = \"redis\"\n");
    let scratch = ScratchConfig::new(Some(&overlay));
    let report = scratch.production().expect_err("redis without a URL");
    assert!(report.to_string().contains("REDIS_URL"), "{report}");

    let mut vars = SECRETS.to_vec();
    vars.push(("REDIS_URL", "redis://redis.internal:6379"));
    load(&scratch.0, "production", &vars).unwrap_or_else(|report| panic!("{report}"));
}

#[test]
fn api_version_must_be_a_supported_version() {
    let overlay =
        SAFE_PRODUCTION.replacen("[app.urls]", "[app.urls]\napi_version = \"1999-01-01\"", 1);
    let report = ScratchConfig::new(Some(&overlay))
        .production()
        .expect_err("unsupported default version");
    assert!(
        report.to_string().contains("app.urls.supported_versions"),
        "{report}"
    );
}
