# Authentication Architecture

This page describes how the Acme reference app wires authentication. Underlay
owns the shared authentication and session behavior; see its [authentication
guide](https://github.com/inflatable-cookie/underlay/blob/rust-v0.20.1/docs/guides/060-authentication.md),
[session management guide](https://github.com/inflatable-cookie/underlay/blob/rust-v0.20.1/docs/guides/065-session-management.md),
and [security guide](https://github.com/inflatable-cookie/underlay/blob/rust-v0.20.1/docs/guides/068-security.md).

## Acme integration

The API builds Underlay's JWT and session services from the configured auth
keys and `[auth]` settings. The default access-token lifetime is 15 minutes and
the default refresh-token lifetime is 30 days; the defaults are set in
[`config/default.toml`](../../../config/default.toml). Token claims, signing,
and session rotation follow Underlay's implementation. Acme's service setup is
in [`local/mod.rs`](../../../apps/acme-api/crates/auth/src/local/mod.rs).

The app supports password registration and login, TOTP and email-code
verification, passkey login and management, password reset, and session
revocation. Underlay's [auth UI guide](https://github.com/inflatable-cookie/underlay/blob/rust-v0.20.1/docs/guides/062-auth-ui-components.md)
covers shared UI behavior.

## Sessions and refresh

Refresh tokens rotate on use. Inside Underlay's replay window (10 seconds by
default), the immediately previous refresh token is accepted and answered with
the current refresh token so concurrent tabs and reloads do not sign the user
out. Replaying a token older than one version, or after the window closes, is
rejected and revokes that session family, as covered by the
[`refresh_replay_revokes_session_family` test](../../../apps/acme-api/crates/auth/src/tests/local_hardening_tests.rs).

The API builds a session fingerprint from the resolved client IP and
User-Agent. Refresh checks compare the available fingerprint values; strict
mismatch handling is configurable. Refresh requests are also limited to 60 per
hour by default, keyed by IP and a shortened User-Agent hash. The settings and
implementation are in [`AuthConfig`](../../../apps/acme-api/crates/auth/src/config.rs)
and [`rate_limit.rs`](../../../apps/acme-api/crates/auth/src/local/rate_limit.rs).

## Browser tokens

Login and refresh responses return the access token and `session_id` in the
response body. In the browser, each app binds Underlay's
`SessionCoordinator` (`@inflatable-cookie/underlay/client/session`) to the API
origin in `hooks.client.ts`, with an app-specific Web Locks name
(`acme-admin-auth-refresh`, `acme-front-auth-refresh`). The coordinator keeps
the access token in memory, shares one refresh per page and across tabs, and
sends it as a Bearer token. Login, register, refresh, logout, CSRF, and public
clients opt out with `session: false`. Server rendering never binds a global
coordinator.

Only HTTP 400, 401, or 403 from refresh ends the session. Network errors, 5xx
responses, and 429 rate limits preserve the session; a 429 displays the retry
notice, and transient failures during startup restoration keep initialization
pending with a retry notice instead of redirecting to `/login` so **Retry
session** runs restoration again. When refresh returns a different `session_id`
from the current session, the coordinator rejects waiting requests without
replaying them and reloads the page so it displays the replacement user.

The API sets the refresh token in the configured HttpOnly cookie; a caller can
request the refresh token in the response body with `X-Auth-Token-Mode: body`.
The `logged_in` cookie is only a browser startup hint, not an authentication
credential. Cookie policy is configured through Underlay's `AuthCookieConfig`;
the API integration is in
[`auth/mod.rs`](../../../apps/acme-api/crates/api/src/routes/shared/auth/mod.rs)
and the client wrapper is in
[`auth-manager.ts`](../../../packages/acme-client/src/utils/auth-manager.ts).

## API surface and JSON

The shared router is the source of truth for auth methods, paths, and route
placement: [`router.rs`](../../../apps/acme-api/crates/api/src/routes/shared/router.rs).
It registers the registration and login flows, refresh and logout, session
listing and revocation, password reset and change, TOTP and email-code
verification, passkey operations, password requirements, and CSRF bootstrap.

HTTP request and response fields are defined in
[`dto/auth.rs`](../../../apps/acme-api/crates/api/src/dto/auth.rs). The API
wire format uses `snake_case` fields, such as `login_state_id` and
`refresh_token`; `acme-client` converts between that format and its
camelCase TypeScript types. The `credential` object in passkey requests is the
exception: it keeps the WebAuthn member names, such as `rawId` and
`clientDataJSON`, and the client sends it unchanged. Refresh and logout accept an omitted
`refresh_token` when the cookie is present. Login responses include the
refresh token in the body only when body token mode is requested.

## Password policy and limits

Acme configures a 12-character minimum password length. Registration and
password-change requests also cap input at 128 characters. The Underlay
strength analyzer supplies the remaining rules, and
`GET /v1/auth/password/requirements` returns them to clients. See
[`config/default.toml`](../../../config/default.toml),
[`dto/auth.rs`](../../../apps/acme-api/crates/api/src/dto/auth.rs), and the
Underlay [security guide](https://github.com/inflatable-cookie/underlay/blob/rust-v0.20.1/docs/guides/068-security.md).

Default hourly rate limits are:

| Operation | Limit key | Limit |
|---|---|---:|
| Login | Normalized email and IP | 10 |
| Registration | IP | 5 |
| Password change | User | 5 |
| Passkey registration, counted at start | User | 5 |
| Passkey login start | Normalized email and IP, or IP alone without an email | 10 |
| Email-code issuance | User | 5 |
| Refresh | Verified token session, otherwise trusted IP | 60 |

The values are configured in [`config/default.toml`](../../../config/default.toml);
the keys are applied in
[`rate_limit.rs`](../../../apps/acme-api/crates/auth/src/local/rate_limit.rs).
The IP is the one the API resolves under its trusted proxy setting, so a
forwarding header from an untrusted caller does not change it. Invalid or missing
refresh tokens without a known IP share one bucket. A limited refresh does not
rotate tokens, revoke the session, or clear cookies.
Each TOTP login state, email code, and backup-code session allows five failed
verification attempts by default. Password lockout begins after five failed
logins and lasts 15 minutes by default. These values are configured alongside
the hourly limits.

Failed login and lockout signals are recorded in `auth.login_attempts` and
evaluated with Underlay's [auth security alerting](https://github.com/inflatable-cookie/underlay/blob/rust-v0.20.1/docs/guides/081-auth-security-alerting.md)
helpers. Acme persists emitted events in `auth.security_alert_events`.

## Auth tables

The migrations define the schema; this page summarizes each table instead of
copying SQL. See the [baseline auth migration](../../../apps/acme-api/migrations/202601301201__baseline_auth.sql)
and later files in [`apps/acme-api/migrations`](../../../apps/acme-api/migrations/).

- `auth.users` holds account identity, role, status, display name, and login
  lockout state.
- `auth.credentials` holds password, TOTP, passkey, and OAuth credential
  records. Passkeys are `type = 'passkey'` credentials, not a separate table.
- `auth.sessions` holds active, expired, and revoked session state, token
  fingerprints and rotation version, expiry, client IP and User-Agent, and
  revocation data.
- Other auth tables in the migration support multi-step auth state, TOTP replay
  protection and backup codes, login attempts, email verification codes,
  verification sessions, and security alert events.
