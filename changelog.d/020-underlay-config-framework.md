# Adopt the Underlay 0.13 config framework

Underlay is pinned to pre-release commit `09bc8dfa`.

Breaking for existing checkouts and deployments:

- Config uses the canonical schema: `[public_api]` is now `[app.urls]`, and the
  `[acme_api.runtime|database|cors|email|auth]` tables moved to the shared
  tables. Update any `config/local.toml`.
- `ENVIRONMENT` is required, and a deployed environment needs its own
  `config/<ENVIRONMENT>.toml`.
- `ACME_S3_*` and `ACME_ALLOW_NOOP_BLOB` are replaced by `BLOB_S3_*` and
  `ALLOW_NOOP_BLOB`. The old names are ignored.
- `config/env-manifest.txt` and `config/required-secrets.txt` are replaced by
  `config/env.toml`.
