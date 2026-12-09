//! Email system factory functions, built from `[services.email]`.

use std::path::Path;

use underlay_config::{EmailSection, SectionError};
use underlay_email::{
    EmailContext, EmailError, EmailManager, EmailManagerConfig, EmailTemplateEngine,
};

/// Error type for email system initialization.
#[derive(Debug, thiserror::Error)]
pub enum EmailInitError {
    #[error(transparent)]
    Section(#[from] SectionError),
    #[error(transparent)]
    Adapter(#[from] EmailError),
    #[error("failed to load email templates: {0}")]
    Templates(String),
}

/// Create an `EmailManager` with the configured adapter.
pub async fn create_email_manager(section: &EmailSection) -> Result<EmailManager, EmailInitError> {
    let config = EmailManagerConfig::from_section(section)?;
    Ok(EmailManager::from_config(&config).await?)
}

/// Load the email templates from the configured directory.
pub fn create_template_engine(
    section: &EmailSection,
) -> Result<EmailTemplateEngine, EmailInitError> {
    EmailTemplateEngine::new(Path::new(&section.templates_dir))
        .map_err(|e| EmailInitError::Templates(e.to_string()))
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
