//! The config tests load: the repository's `config/` stack under
//! `ENVIRONMENT=test`, with throwaway JWT keys.

use std::sync::OnceLock;

use acme_infra::{config_loader, AppConfig, API_SERVICES};
use underlay_auth::jwt::KeyPair;

/// Load the test config once per process. `ENVIRONMENT=test` ignores
/// `local.toml`; the database URL comes from the process environment.
///
/// # Panics
///
/// Panics when the config stack is invalid or no database URL is set.
pub fn test_config() -> &'static AppConfig {
    static CONFIG: OnceLock<AppConfig> = OnceLock::new();
    CONFIG.get_or_init(|| {
        let keys = KeyPair::generate().expect("generate test JWT keys");
        config_loader()
            .config_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../../config"))
            .require(API_SERVICES)
            .env_override("ENVIRONMENT", "test")
            .env_override("AUTH_JWT_PRIVATE_KEY", &keys.private_key_pkcs8_der_b64)
            .env_override("AUTH_JWT_PUBLIC_KEY", keys.public_key_raw_b64())
            .load()
            .expect("test config should load")
    })
}
