# Adopt Underlay rust-v0.16.0 and ts-v0.17.0

- Pins Underlay to `rust-v0.16.0` for the Cargo crates and `ts-v0.17.0` for
  `@inflatable-cookie/underlay`. Its embedded TypeScript config is used; no
  standalone `config-v*` train is pinned. Wire contract 1.0 is unchanged and
  the config contract moves to 3.0.
- Refreshes `Cargo.lock` and `bun.lock` for the Underlay entries only.
- Underlay removed the deprecated `PUBLIC_*` URL bridge. This repo declares
  none of those keys and already reads `app.urls.api_base_url`; the Effigy dev
  profiles still provide `EFFIGY_PROFILE_API_PUBLIC_URL`.
- Updates the README pins, the Underlay guide links and the deployment note to
  the new train. The README Cargo pin had drifted to `rust-v0.15.1` while the
  manifests said `rust-v0.15.2`.
