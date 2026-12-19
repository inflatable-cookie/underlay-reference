use super::*;

impl AcmeLocalAuthService {
    /// Consume one slot of an hourly rate limit and translate the outcome.
    ///
    /// Every auth rate limit is the same decision — take a slot, and if the
    /// bucket is full report how long to wait — differing only in the key and
    /// the configured hourly ceiling. Keeping that in one place means a new
    /// limit cannot accidentally ship a different denial shape or forget to
    /// increment.
    async fn enforce_hourly_rate_limit(&self, key: &str, per_hour: u32) -> AuthResult<()> {
        let rl_config = RateLimitConfig::per_hour(per_hour.into());

        let result = self
            .rate_limiter
            .check_and_increment(key, &rl_config)
            .await
            .map_err(|e| AuthError::Internal(format!("Rate limit error: {}", e)))?;

        if result.is_denied() {
            return Err(AuthError::RateLimited {
                retry_after_seconds: result.retry_after_secs(),
            });
        }

        Ok(())
    }

    /// Check rate limit for login attempts.
    pub(super) async fn check_login_rate_limit(
        &self,
        email: &str,
        ip: Option<&str>,
    ) -> AuthResult<()> {
        let key = match ip {
            Some(ip) => format!("login:{}:{}", email.to_lowercase(), ip),
            None => format!("login:{}", email.to_lowercase()),
        };

        self.enforce_hourly_rate_limit(&key, self.config.login_rate_limit_per_hour)
            .await
    }

    /// Check rate limit for registration attempts.
    pub(super) async fn check_register_rate_limit(&self, ip: Option<&str>) -> AuthResult<()> {
        let Some(ip) = ip else {
            return Ok(()); // Can't rate limit without IP
        };

        self.enforce_hourly_rate_limit(
            &format!("register:{}", ip),
            self.config.register_rate_limit_per_hour,
        )
        .await
    }

    /// Check rate limit for password change attempts.
    pub(super) async fn check_password_change_rate_limit(&self, user_id: Uuid) -> AuthResult<()> {
        self.enforce_hourly_rate_limit(
            &format!("password_change:{}", user_id),
            self.config.password_change_rate_limit_per_hour,
        )
        .await
    }

    /// Count a passkey registration. Called at start only: finish needs the
    /// single-use state that start issues.
    pub(super) async fn check_passkey_register_rate_limit(&self, user_id: Uuid) -> AuthResult<()> {
        self.enforce_hourly_rate_limit(
            &format!("passkey_register:{}", user_id),
            self.config.passkey_register_rate_limit_per_hour,
        )
        .await
    }

    /// Check rate limit for passkey login start.
    ///
    /// Keyed per client, so one caller cannot use up another's slots. With no
    /// client IP, only a sign-in that names an email is limited.
    pub(super) async fn check_passkey_login_rate_limit(
        &self,
        email: Option<&str>,
        ip: Option<&str>,
    ) -> AuthResult<()> {
        let key = match (email, ip) {
            (Some(email), Some(ip)) => format!("passkey_login:{}:{}", email.to_lowercase(), ip),
            (Some(email), None) => format!("passkey_login:{}", email.to_lowercase()),
            (None, Some(ip)) => format!("passkey_login_discoverable:{}", ip),
            (None, None) => return Ok(()),
        };

        self.enforce_hourly_rate_limit(&key, self.config.passkey_login_rate_limit_per_hour)
            .await
    }

    /// Limit verified refresh tokens per session, and all other attempts per IP.
    /// When the trusted client IP is unavailable, invalid attempts share one bucket.
    pub async fn check_refresh_rate_limit(
        &self,
        token: Option<&str>,
        fingerprint: &crate::SessionFingerprint,
    ) -> AuthResult<()> {
        let ip = fingerprint.ip_address.as_deref();
        let key = match token.and_then(|token| self.refresh_jwt.verify_refresh_token(token).ok()) {
            Some(claims) => format!("refresh:session:{}", claims.session_id),
            None => format!("refresh:ip:{}", ip.unwrap_or("unknown")),
        };
        self.enforce_hourly_rate_limit(&key, self.config.refresh_rate_limit_per_hour)
            .await
    }
}
