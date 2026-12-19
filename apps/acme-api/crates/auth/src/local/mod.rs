use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::time::SystemTime;

use crate::config::AuthConfig;
use crate::redis_rate_limit::RateLimitBackendType;
use acme_core::Uuid;
use acme_db::auth::{
    consume_verification_session, create_verification_session, EmailTotpPurpose,
    VerificationMethod, VerificationSessionRow,
};

use underlay_auth::jwt::{JwtBehaviorDefaults, JwtConfig, JwtService};
#[allow(unused_imports)] // Prepared for future OAuth implementation
use underlay_auth::oauth::{
    GoogleOAuthAppService, GoogleOAuthConfig, GoogleOAuthService, OAuthCallbackRequest,
    OAuthLoginState, OAuthStart, OAuthTokenCipher, TokenSet, AUTH_OAUTH_SECRET_KEY_ENV,
};
use underlay_auth::password::{
    Argon2Hasher, PasswordHasherExt, PasswordStrengthAnalyzer, PasswordVerifierExt,
};
use underlay_auth::ratelimit::{InMemoryBackend, RateLimitBackend, RateLimitConfig};
use underlay_auth::state_postgres::{AuthStateError, AuthStateStore};
use underlay_auth::totp::{TotpConfig, TotpService, TwoFactorCode, TwoFactorVerified};
use underlay_auth::webauthn::{WebAuthnConfig, WebAuthnService};
use underlay_auth::{
    AuthError, AuthResult, Credential, CredentialMetadata, CredentialType, RoleSet, SecretCipher,
    Session, SessionStatus, User, UserStatus,
};

use crate::rate_limiter::DynamicRateLimiter;
use crate::redis_rate_limit::RedisRateLimitBackend;
use webauthn_rs_proto::{attest::RegisterPublicKeyCredential, auth::PublicKeyCredential};

mod auth_state;
pub(crate) mod helpers;
mod lockout;
mod login;
mod passkey;
mod password;
mod password_reset;
mod rate_limit;
mod session;
mod totp;
mod user;

async fn verify_password_blocking(
    hasher: Argon2Hasher,
    password: Vec<u8>,
    secret_encrypted: String,
) -> AuthResult<bool> {
    tokio::task::spawn_blocking(move || {
        hasher
            .verify_password(&password, &secret_encrypted)
            .map_err(|_| AuthError::Internal("Failed to verify password".into()))
    })
    .await
    .map_err(|_| AuthError::Internal("Failed to verify password".into()))?
}

async fn hash_password_blocking(hasher: Argon2Hasher, password: Vec<u8>) -> AuthResult<String> {
    tokio::task::spawn_blocking(move || {
        hasher
            .hash_password(&password)
            .map_err(|_| AuthError::Internal("Failed to hash password".into()))
    })
    .await
    .map_err(|_| AuthError::Internal("Failed to hash password".into()))?
}

fn map_auth_state_error(err: AuthStateError) -> AuthError {
    match err {
        AuthStateError::InvalidOrExpired => {
            AuthError::BadRequest("Invalid or expired auth state".into())
        }
        AuthStateError::Encode(_) | AuthStateError::Decode(_) => {
            AuthError::Internal("Failed to encode auth state".into())
        }
        AuthStateError::Db(_) => AuthError::Internal("DB error".into()),
        // AuthStateError is #[non_exhaustive]; map any future/config variant
        // (e.g. InvalidTableName) to an internal error.
        _ => AuthError::Internal("Auth state error".into()),
    }
}

/// True only inside the bounded non-deployed set (local, effigy, test), where
/// a missing startup secret may warn instead of failing.
///
/// `dev` is a deployed environment and is deliberately excluded. Takes the
/// environment the caller already resolved rather than re-reading it: two
/// independent resolutions could disagree, and this one gates a secret.
fn allows_degraded_startup(environment: acme_infra::Environment) -> bool {
    !environment.is_deployed()
}

#[derive(Debug, Clone)]
pub enum LoginStartOutcome {
    Complete {
        session: Box<AuthSession>,
        role: String,
    },
    TwoFactorRequired {
        login_state_id: Uuid,
    },
    /// Email verification required (when no TOTP/passkey configured and email fallback enforced).
    /// The route handler should call email_totp.request_code() with the provided user info.
    EmailVerificationRequired {
        login_state_id: Uuid,
        user_id: Uuid,
        email: String,
    },
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
struct LoginTwoFactorState {
    user_id: String,
    client_fingerprint: String,
    attempts: u32,
}

/// Client fingerprint for session tracking and validation.
///
/// Used to detect suspicious token refresh attempts from different
/// clients than the session was created with.
#[derive(Debug, Clone, Default)]
pub struct SessionFingerprint {
    /// Client IP address (from X-Forwarded-For or X-Real-IP).
    pub ip_address: Option<String>,
    /// User-Agent header value.
    pub user_agent: Option<String>,
}

impl SessionFingerprint {
    /// Create a new fingerprint with the given values.
    pub fn new(ip_address: Option<String>, user_agent: Option<String>) -> Self {
        Self {
            ip_address,
            user_agent,
        }
    }

    /// Check if fingerprint matches another (for refresh validation).
    ///
    /// Returns true if fingerprints are compatible:
    /// - If either has no IP, IP check is skipped
    /// - If either has no User-Agent, UA check is skipped
    /// - Both must match if both are present
    pub fn matches(&self, other: &SessionFingerprint) -> bool {
        // IP check - skip if either is None
        let ip_matches = match (&self.ip_address, &other.ip_address) {
            (Some(a), Some(b)) => a == b,
            _ => true, // Skip check if either is missing
        };

        // User-Agent check - skip if either is None
        let ua_matches = match (&self.user_agent, &other.user_agent) {
            (Some(a), Some(b)) => a == b,
            _ => true,
        };

        ip_matches && ua_matches
    }

    /// Check if there's a significant mismatch worth logging.
    ///
    /// Returns a description of what changed, or None if compatible.
    pub fn mismatch_description(&self, other: &SessionFingerprint) -> Option<String> {
        let mut mismatches = Vec::new();

        if let (Some(a), Some(b)) = (&self.ip_address, &other.ip_address) {
            if a != b {
                mismatches.push(format!("IP changed from {} to {}", a, b));
            }
        }

        if let (Some(a), Some(b)) = (&self.user_agent, &other.user_agent) {
            if a != b {
                mismatches.push("User-Agent changed".to_string());
            }
        }

        if mismatches.is_empty() {
            None
        } else {
            Some(mismatches.join(", "))
        }
    }
}

pub struct AcmeLocalAuthService {
    pool: sqlx::PgPool,
    auth_state: AuthStateStore,
    password_hasher: Argon2Hasher,
    password_analyzer: PasswordStrengthAnalyzer,
    totp: TotpService,
    webauthn: WebAuthnService,
    webauthn_rp_id: String,
    webauthn_rp_origin: String,
    #[allow(dead_code)] // Prepared for future OAuth implementation
    google_oauth: Option<GoogleOAuthAppService>,
    #[allow(dead_code)] // Prepared for future OAuth implementation
    oauth_cipher: Option<OAuthTokenCipher>,
    rate_limiter: DynamicRateLimiter,
    refresh_jwt: JwtService,
    config: AuthConfig,
    /// Canonical cipher for new TOTP secret writes (enc:v1: format).
    totp_cipher: Option<SecretCipher>,
    /// Legacy format reader for TOTP rows written before SecretCipher.
    encryption: Option<acme_infra::EncryptionService>,
    /// Canonical session rotation state machine (underlay-auth session).
    sessions: underlay_auth::session::SessionService<
        crate::session_repo::AcmeSessionRepo,
        crate::session_repo::AcmeAccountProvider,
    >,
    argon2_memory_kb: u32,
    argon2_iterations: u32,
    argon2_parallelism: u32,
}

impl AcmeLocalAuthService {
    pub fn pool(&self) -> &sqlx::PgPool {
        &self.pool
    }

    pub fn webauthn_rp_id(&self) -> &str {
        &self.webauthn_rp_id
    }

    pub fn webauthn_rp_origin(&self) -> &str {
        &self.webauthn_rp_origin
    }

    /// Build from the config the binary already loaded.
    ///
    /// Bootstrap owns config resolution. Reloading the stack here would give
    /// the auth service its own view of the environment, which could silently
    /// diverge from the posture `main` already validated.
    pub fn from_config(pool: sqlx::PgPool, config: &acme_infra::AppConfig) -> AuthResult<Self> {
        let environment = config.env;
        let auth = &config.shared.auth;
        let urls = &config.shared.app.urls;

        let private_key = auth
            .jwt_private_key
            .as_ref()
            .ok_or_else(|| AuthError::Internal("AUTH_JWT_PRIVATE_KEY not set".to_string()))?;
        let public_key = auth
            .jwt_public_key
            .as_ref()
            .ok_or_else(|| AuthError::Internal("AUTH_JWT_PUBLIC_KEY not set".to_string()))?;
        let cfg = JwtConfig::from_values(
            private_key.expose().to_owned(),
            public_key.expose().to_owned(),
            JwtBehaviorDefaults {
                access_token_lifetime_minutes: auth.jwt_access_token_lifetime_minutes,
                refresh_token_lifetime_days: auth.jwt_refresh_token_lifetime_days,
                issuer: auth.jwt_issuer.clone(),
                audience: auth.jwt_audience.clone(),
                leeway_seconds: auth.jwt_leeway_seconds,
            },
        );
        let jwt = JwtService::new(cfg).map_err(AuthError::from)?;

        let rate_limit_backend = match config.app.rate_limit.backend {
            acme_infra::RateLimitBackend::Memory => RateLimitBackendType::InMemory,
            acme_infra::RateLimitBackend::Redis => RateLimitBackendType::Redis,
        };
        let redis_url = config.app.rate_limit.redis_url.as_ref().map_or_else(
            || "redis://localhost:6379".to_string(),
            |url| url.expose().to_owned(),
        );

        let absolute_session_timeout =
            std::time::Duration::from_secs(auth.absolute_session_timeout_days * 24 * 60 * 60);

        let auth_config = AuthConfig {
            login_rate_limit_per_hour: auth.login_rate_limit_per_hour,
            register_rate_limit_per_hour: auth.register_rate_limit_per_hour,
            password_change_rate_limit_per_hour: auth.password_change_rate_limit_per_hour,
            passkey_register_rate_limit_per_hour: auth.passkey_register_rate_limit_per_hour,
            passkey_login_rate_limit_per_hour: auth.passkey_login_rate_limit_per_hour,
            refresh_rate_limit_per_hour: auth.refresh_rate_limit_per_hour,
            refresh_fingerprint_strict: auth.refresh_fingerprint_strict,
            rate_limit_backend,
            redis_url,
            max_totp_attempts: auth.max_totp_attempts,
            max_email_code_attempts: auth.max_email_code_attempts,
            max_backup_code_attempts: auth.max_backup_code_attempts,
            totp_state_timeout: std::time::Duration::from_secs(auth.totp_state_timeout_secs),
            email_state_timeout: std::time::Duration::from_secs(auth.email_state_timeout_secs),
            verification_session_timeout: std::time::Duration::from_secs(
                auth.verification_session_timeout_secs,
            ),
            rate_limit_cleanup_interval: std::time::Duration::from_secs(
                auth.rate_limit_cleanup_interval_secs,
            ),
            absolute_session_timeout,
            rate_limit_retry_after_short: std::time::Duration::from_secs(
                auth.rate_limit_retry_after_short_secs,
            ),
            rate_limit_retry_after_long: std::time::Duration::from_secs(
                auth.rate_limit_retry_after_long_secs,
            ),
            max_failed_logins: auth.max_failed_logins,
            lockout_duration: std::time::Duration::from_secs(auth.lockout_duration_secs),
            security_alert_window: std::time::Duration::from_secs(auth.security_alert_window_secs),
            security_alert_cooldown: std::time::Duration::from_secs(
                auth.security_alert_cooldown_secs,
            ),
            security_alert_failed_attempts_threshold: auth.security_alert_failed_attempts_threshold,
            security_alert_distinct_users_threshold: auth.security_alert_distinct_users_threshold,
            security_alert_lockouts_threshold: auth.security_alert_lockouts_threshold,
            email_code_expiry: std::time::Duration::from_secs(auth.email_code_expiry_secs),
            max_email_codes_per_hour: auth.max_email_codes_per_hour,
        };

        let totp = TotpService::new(Some(match &auth.totp_issuer {
            Some(issuer) => TotpConfig::default().with_issuer(issuer.clone()),
            None => TotpConfig::default(),
        }));

        // WebAuthn relying party configuration
        let webauthn_config = WebAuthnConfig::from_section(auth, urls)
            .map_err(|err| AuthError::Internal(err.to_string()))?;
        let webauthn_rp_id = webauthn_config.rp_id().to_owned();
        let webauthn_rp_origin = webauthn_config.rp_origin().to_owned();
        let webauthn = WebAuthnService::new(webauthn_config)?;

        // Google login stays disabled unless all three values are configured.
        let google_oauth = match (
            &auth.google_client_id,
            &auth.google_client_secret,
            &auth.google_redirect_uri,
        ) {
            (Some(id), Some(secret), Some(redirect)) => GoogleOAuthService::new(
                GoogleOAuthConfig::new(id.clone(), secret.expose(), redirect.clone()),
            )
            .ok()
            .map(GoogleOAuthAppService::new),
            _ => None,
        };

        let oauth_cipher = auth.oauth_secret_key.as_ref().and_then(|key| {
            OAuthTokenCipher::from_key_string(AUTH_OAUTH_SECRET_KEY_ENV, key.expose()).ok()
        });

        // Rate limiter with background cleanup
        let rate_limiter = match auth_config.rate_limit_backend {
            RateLimitBackendType::InMemory => DynamicRateLimiter::in_memory(
                InMemoryBackend::with_cleanup(auth_config.rate_limit_cleanup_interval),
            ),
            RateLimitBackendType::Redis => {
                let redis_backend =
                    RedisRateLimitBackend::new(&auth_config.redis_url).map_err(|e| {
                        AuthError::Internal(format!(
                            "Failed to connect to Redis for rate limiting: {}",
                            e
                        ))
                    })?;
                DynamicRateLimiter::redis(redis_backend)
            }
        };

        // Argon2 password hashing parameters, from `[auth]`.
        let argon2_memory_kb = auth.argon2_memory_kb;
        let argon2_iterations = auth.argon2_iterations;
        let argon2_parallelism = auth.argon2_parallelism;

        let password_hasher =
            Argon2Hasher::with_params(argon2_memory_kb, argon2_iterations, argon2_parallelism);

        // Initialize ciphers for TOTP secrets. New writes use the canonical
        // SecretCipher (enc:v1:); the legacy EncryptionService stays as a
        // read-path for rows written before the migration.
        let encryption_key = auth.encryption_key.as_ref().map(|key| key.expose());
        let totp_cipher = encryption_key
            .map(|key| SecretCipher::from_key_string("ENCRYPTION_KEY", key))
            .transpose()?;
        let encryption =
            encryption_key.and_then(|key| acme_infra::EncryptionService::from_base64_key(key).ok());
        if totp_cipher.is_none() {
            if allows_degraded_startup(environment) {
                tracing::warn!(
                    "ENCRYPTION_KEY not set - TOTP secrets will be stored in plaintext. \
                     Allowed only because this is a bounded non-deployed environment"
                );
            } else {
                return Err(AuthError::Internal(
                    "ENCRYPTION_KEY must be set outside local/effigy/test environments".into(),
                ));
            }
        }

        let sessions = underlay_auth::session::SessionService::new(
            jwt.clone(),
            crate::session_repo::AcmeSessionRepo::new(pool.clone()),
            crate::session_repo::AcmeAccountProvider::new(pool.clone()),
        )
        .with_config(
            underlay_auth::session::SessionServiceConfig::default()
                .with_absolute_session_timeout(auth_config.absolute_session_timeout),
        );

        Ok(Self {
            auth_state: AuthStateStore::new(pool.clone()),
            pool,
            password_hasher,
            password_analyzer: PasswordStrengthAnalyzer::new()
                .with_min_length(auth.password_min_length),
            totp,
            webauthn,
            webauthn_rp_id,
            webauthn_rp_origin,
            google_oauth,
            oauth_cipher,
            rate_limiter,
            refresh_jwt: jwt,
            config: auth_config,
            totp_cipher,
            encryption,
            sessions,
            argon2_memory_kb,
            argon2_iterations,
            argon2_parallelism,
        })
    }
}

// ========================================================================
// Public types
// ========================================================================

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct TotpSetupResult {
    pub setup_id: Uuid,
    pub otpauth_uri: String,
    pub qr_svg: String,
    pub backup_codes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct TotpSetupState {
    secret_base32: String,
    backup_code_hashes: Vec<String>,
    metadata: CredentialMetadata,
}

#[derive(Debug, Clone)]
pub struct TwoFactorStatus {
    pub has_totp_configured: bool,
    pub has_passkey_configured: bool,
    pub totp_enabled_at: Option<DateTime<Utc>>,
    pub passkey_count: u32,
}

#[derive(Debug, Clone)]
struct TotpDetails {
    credential_id: Uuid,
    secret_base32: String,
    last_counter: u64,
    backup_code_hashes: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct GoogleOAuthStartResult {
    pub authorization_url: String,
    pub state_id: Uuid,
}

#[derive(Debug, Clone)]
pub struct PasskeyRecord {
    pub credential: Credential,
    pub display_name: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AuthSession {
    pub user: User,
    pub session: Session,
    pub access_token: String,
    pub refresh_token: String,
}

#[derive(Debug, Clone)]
struct Tokens {
    access_token: String,
    refresh_token: String,
}

// ========================================================================
// Auth Provider trait implementation
// ========================================================================

#[derive(Clone)]
pub struct AcmeLocalAuthProvider {
    service: std::sync::Arc<AcmeLocalAuthService>,
}

impl AcmeLocalAuthProvider {
    pub fn new(service: std::sync::Arc<AcmeLocalAuthService>) -> Self {
        Self { service }
    }
}

#[cfg(test)]
#[path = "../tests/local_hardening_tests.rs"]
mod local_hardening_tests;

#[async_trait]
impl underlay_auth::AuthProvider for AcmeLocalAuthProvider {
    async fn authenticate_bearer(
        &self,
        bearer_token: &str,
    ) -> AuthResult<underlay_auth::Principal> {
        let (user_id, roles) = self.service.verify_access_principal(bearer_token).await?;
        Ok(underlay_auth::Principal {
            user_id,
            roles: RoleSet::new(roles),
        })
    }
}
