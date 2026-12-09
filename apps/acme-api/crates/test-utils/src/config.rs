//! The config tests load: the repository's `config/` stack under
//! `ENVIRONMENT=test`, with throwaway JWT keys.

use std::sync::OnceLock;

use acme_infra::{config_loader, AppConfig, API_SERVICES};
use underlay_auth_jwt::KeyPair;

/// Variables a test run may pass through. Nothing else from the process
/// environment reaches test config.
const PASSTHROUGH: &[&str] = &["DATABASE_URL", "TEST_DATABASE_URL"];

/// Load the test config once per process.
///
/// # Panics
///
/// Panics when the config stack is invalid or no database URL is set.
pub fn test_config() -> &'static AppConfig {
    static CONFIG: OnceLock<AppConfig> = OnceLock::new();
    CONFIG.get_or_init(|| {
        let keys = KeyPair::generate().expect("generate test JWT keys");
        let mut vars: Vec<(String, String)> = PASSTHROUGH
            .iter()
            // env-authority: keys DATABASE_URL, TEST_DATABASE_URL
            .filter_map(|name| Some(((*name).to_string(), std::env::var(name).ok()?)))
            .collect();
        vars.extend([
            ("ENVIRONMENT".to_string(), "test".to_string()),
            (
                "AUTH_JWT_PRIVATE_KEY".to_string(),
                keys.private_key_pkcs8_der_b64.clone(),
            ),
            (
                "AUTH_JWT_PUBLIC_KEY".to_string(),
                keys.public_key_raw_b64().to_string(),
            ),
        ]);
        config_loader()
            .config_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../../config"))
            .require(API_SERVICES)
            .env_source(vars)
            .load()
            .expect("test config should load")
    })
}
