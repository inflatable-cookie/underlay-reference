### Changed

- Move Underlay to `rust-v0.20.1` and `ts-v0.20.1`.
- Replace `acme-client`'s local token store, `refreshOnce`, and `sharedRefreshInFlight` refresh handling with Underlay's `@inflatable-cookie/underlay/client/session` coordinator, bound per API origin in the browser only with app-specific lock names (`acme-admin-auth-refresh`, `acme-front-auth-refresh`).
- Opt login, register, refresh, logout, CSRF, password reset, and health clients out with `session: false`; leave 401 refresh to the coordinator instead of running a second refresh in `configureAuth`.
- Pass `sessionId` from login and refresh responses and reload the page when another user's session replaces the current one.
- Keep the session on transient refresh errors (network errors, 5xx, and 429) and sign out only on 400, 401, or 403. During startup restoration without a loaded user, keep initialization pending and show a retry notice instead of redirecting to `/login` so **Retry session** retries restoration.
- Update `refresh_replay_revokes_session_family` to cover Underlay 0.20.1's replay window for the immediately previous token and session-family revocation for older superseded tokens.
