//! Cross-cutting infrastructure (config, logging).

mod blob;
mod config;
pub mod email;
pub mod encryption;

pub use blob::{create_blob_adapter, BlobInitError};
pub use config::{
    config_loader, load_config, log_effective_config, AcmeSection, AppConfig, EmailSection,
    Environment, RateLimitBackend, RateLimitSection, API_SERVICES, DB_TOOL_SERVICES, JOBS_SERVICES,
};
pub use email::{create_email_manager, create_template_engine, EmailBranding, EmailInitError};
pub use encryption::{generate_encryption_key, EncryptionError, EncryptionService};

/// Initialise structured logging and tracing subscribers.
///
/// - In `Local`, `Effigy` and `Test`, logs are emitted as pretty text for readability.
/// - In `Dev`, `Staging` and `Prod` (deployed), logs are emitted as JSON.
/// - `RUST_LOG` can override `logging.level`.
pub fn init_tracing(config: &AppConfig) {
    underlay_core::telemetry::init_tracing_for_env(config.env, &config.shared.logging.level);
}
