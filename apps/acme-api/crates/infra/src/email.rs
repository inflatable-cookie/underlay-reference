//! Email system factory functions, built from `[services.email]`.

use std::path::Path;
use std::sync::Arc;

use underlay_config::{EmailSection, SectionError};
use underlay_email::{
    AdapterType, EmailAdapter, EmailContext, EmailManager, EmailManagerConfig, EmailTemplateEngine,
    NoopAdapter, SmtpAdapter,
};

/// Error type for email system initialization.
#[derive(Debug, thiserror::Error)]
pub enum EmailInitError {
    #[error(transparent)]
    Section(#[from] SectionError),
    #[error("email initialization error: {0}")]
    Adapter(String),
}

/// Create an `EmailManager` with the configured adapter.
pub fn create_email_manager(section: &EmailSection) -> Result<EmailManager, EmailInitError> {
    let config = EmailManagerConfig::from_section(section)?;
    let adapter: Arc<dyn EmailAdapter> = match config.adapter_type() {
        AdapterType::Noop => Arc::new(NoopAdapter::new()),
        AdapterType::Smtp(smtp) => Arc::new(
            SmtpAdapter::new(smtp)
                .map_err(|e| EmailInitError::Adapter(format!("SMTP adapter: {e}")))?,
        ),
        AdapterType::Ses(_) => {
            return Err(EmailInitError::Adapter(
                "SES adapter requires ses feature and async initialization".to_string(),
            ));
        }
    };

    Ok(EmailManager::new(adapter, config.default_from().clone()))
}

/// Load the email templates from the configured directory.
pub fn create_template_engine(
    section: &EmailSection,
) -> Result<EmailTemplateEngine, EmailInitError> {
    EmailTemplateEngine::new(Path::new(&section.templates_dir))
        .map_err(|e| EmailInitError::Adapter(format!("failed to load email templates: {e}")))
}

/// App-level values every email template receives.
#[derive(Debug, Clone, Default)]
pub struct EmailBranding {
    pub app_name: String,
    pub app_url: String,
    pub support_email: String,
}

impl From<&EmailSection> for EmailBranding {
    fn from(section: &EmailSection) -> Self {
        Self {
            app_name: section.app_name.clone().unwrap_or_default(),
            app_url: section.app_url.clone().unwrap_or_default(),
            support_email: section.support_email.clone().unwrap_or_default(),
        }
    }
}

impl EmailBranding {
    /// A template context pre-populated with these values.
    pub fn context(&self) -> EmailContext {
        EmailContext::with_app_info(&self.app_name, &self.app_url, &self.support_email)
    }
}
