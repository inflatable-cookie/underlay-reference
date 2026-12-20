# Underlay Reference Implementation

A complete, working reference implementation for bootstrapping new Underlay-based projects. A new app starts from a full copy of this workspace and renames `acme` to its own name; Underlay owns
[those steps](https://github.com/inflatable-cookie/underlay/blob/main/templates/README.md)
and the [workspace contract](https://github.com/inflatable-cookie/underlay/blob/main/docs/knowledge/contracts/024-new-app-bootstrap-and-bring-up.md)
behind them.

## Structure

```
underlay-reference/
├── apps/
│   ├── acme-api/      # Rust backend (API server + background jobs)
│   ├── acme-admin/    # SvelteKit admin frontend
│   └── acme-front/    # SvelteKit public frontend
├── packages/
│   ├── acme-client/   # TypeScript API client library
│   └── acme-ui/       # Shared UI components
├── docs/              # Documentation authority
├── config/            # Workspace-root config stack
├── package.json       # Root Bun workspace manifest
├── bun.lock           # One root lockfile
└── effigy.toml        # Root Effigy catalog
```

One Git repository owns the whole workspace. Runtime applications live under
`apps/*`, reusable internal libraries under `packages/*`, and docs authority is
root `docs/`. Names stay product-specific; the role map above is the contract.

The JavaScript workspace is declared once in the root `package.json`
(`apps/acme-admin`, `apps/acme-front`, `packages/acme-client`,
`packages/acme-ui`) with one root `bun.lock` and no child lockfiles. Internal
package edges use `workspace:*`. `apps/acme-api` is Rust-only and keeps its own
app-local Cargo workspace, so it is not a JavaScript workspace member.

Committed application dependencies resolve Underlay from Git, not from sibling
source paths, pinned to the released Underlay tags (`rust-v0.21.0` for Cargo
and `ts-v0.21.0` for npm).

## Documentation Authority

Reference-app knowledge and intent live in `docs/`.

- Start with `docs/README.md`
- Use `docs/knowledge/vision.md` for the long-term role of the repo
- Use `docs/knowledge/architecture/000-overview.md` for the package map and system layout
- Use `docs/knowledge/architecture/product-guardrails.md` for the active retained-surface guardrails
- Use `docs/knowledge/contracts/working-rules.md` for the working rules
- Use `docs/knowledge/operations/reference-implementation-notes.md` for implementation notes and validation commands
- Use the Nucleus plan (`plan.get`) for what matters next

`AGENTS.md` files in this repository are intentionally kept lean and point back to that docs authority.

## Effigy-First Workspace Loop

Use Effigy as the default command surface from the workspace root:

```bash
effigy tasks
effigy workspace:js:prepare
effigy health
effigy validate
```

`workspace:js:prepare` is the one frozen root install
(`bun install --frozen-lockfile`) for the whole JavaScript workspace. Do not run
per-package installs.

### Tests

`effigy test --plan` prints the resolved plan before anything runs — the
targets, the suite chosen per target, and the evidence Effigy used to choose
it. Read it first when test shape matters:

```bash
effigy test --plan
effigy test
effigy test acme-api
```

`effigy test` runs four targets: `acme-api` on the configured `rust` suite
(`oxide test --workspace`), and `acme-admin`, `acme-client` and `acme-front` on
`vitest`. The plan header reports `targets: 4`; read it rather than counting
summary rows.

The admin and front suites prepare their own public config. Under Vitest each
app loads fixed stub values instead of the generated module, so `effigy test`
works as the first command after `effigy workspace:js:prepare`, with
`ENVIRONMENT` unset and no vault unlocked. Test runs never write
`public-api.generated.ts`; dev, build and validate still generate it and still
require `ENVIRONMENT`.

The root plan contains this repository's catalogs only. Underlay and Poodle
are released application dependencies, not sibling catalog checkouts.
Database-backed Rust tests are marked ignored with a reason in normal QA.
`effigy dev:test` runs the full Rust suite, including those tests, against the
disposable Postgres-only `test-db` profile. Every test creates its own database
from the migrator, so the profile needs no listener and `dev:test` runs beside
a live `effigy dev`.

### Conformance

```bash
effigy qa:conformance
```

Runs the three Underlay checkers — consumer security, workspace shape and
env/secret authority — from the installed `@inflatable-cookie/underlay` package.
They read this repository only; no sibling Underlay checkout is required.
`qa:workspace-shape` also passes `--check-contracts`, so the installed Rust and
TypeScript crates must offer the wire and config contracts the package expects.

First-time bring-up from another directory:

```bash
effigy bootstrap git@github.com:inflatable-cookie/underlay-reference.git
```

Add `--start` for interactive startup; see Quick Start below for the
unlock-first headless sequence.

Common workspace commands:

```bash
effigy dev
effigy qa
effigy qa:docs
effigy qa:northstar
effigy state:local
effigy acme-api/migration:reset
```

Root `effigy state:local` orchestrates the local schema and dev-overlay stack. Package-owned `migration:*` tasks stay in `apps/acme-api/` and resolve through child-catalog routing from the workspace root.

## Config And Secrets Policy

- shared non-secret behavior belongs in the workspace-root config stack:
  `config/default.toml` plus `config/<ENVIRONMENT>.toml` (for example
  `config/effigy.toml`, the shared dev stack) plus optional `config/local.toml`
- **`config/local.toml` is for personal, machine-local overrides only** — it
  layers last, so anything duplicated from `effigy.toml` silently wins on your
  machine. After pulling the config convergence (2026-08), strip existing
  `local.toml` files back to personal tweaks; the shared dev-stack config now
  lives in the committed `config/effigy.toml`
- `apps/acme-admin/` and `apps/acme-front/` generate public runtime config from the root
  stack rather than reading `.env` files
- true secrets move through Effigy-managed runtime injection or the local
  secrets vault, not committed or ad hoc `.env` files

### Secrets Bootstrap

`config/env.toml` declares every key and its vault targets; root `effigy.toml`
`[secrets.keys]` must agree. `effigy secrets list` shows which keys are
unconditional and where each is injected:

```bash
effigy secrets init          # create the local vault (once per clone; prompts for a new passphrase)
effigy secrets list          # declared keys, targets, and required flags
effigy secrets doctor        # declaration/backend check; never reads values
effigy secrets set <name>    # store one value; prompts, never echoes
effigy secrets unlock        # unlock the local vault before starting dev
```

`effigy secrets init` asks for a new vault passphrase in an interactive
terminal, or accepts it headless through `EFFIGY_SECRET_PASSPHRASE`; it refuses
when the vault already exists. The vault lives at `.effigy/secrets/local.vault`
and is gitignored. Values are never printed and never committed.

`auth_jwt_private_key` and `auth_jwt_public_key` are `required = true`: the API
refuses to start without them in every environment. You do not normally set
them by hand — the Effigy bundle's generate hook fills the generatable dev keys
on first secrets-required task startup. Unlock the vault before starting dev;
in a headless shell, provide its passphrase through `EFFIGY_SECRET_PASSPHRASE`
when running `effigy secrets init` or `effigy secrets unlock`.

Every key this workspace declares is an app-process key, and its `targets` say
so: `tasks` (plus `rhai` for the generator) delivers it to a task's process,
which is how the API and jobs receive secrets in the hybrid profiles and in
`dev:container`. No backing service and no container entrypoint reads one, so
none of them carries `containers`, and a backing-only start —
`effigy container up`, or the database auto-start behind a DB-backed selector —
runs with the vault locked. A `secrets = "required"` session (`effigy dev`,
`effigy dev:container`, `effigy dev:test`) still needs the vault unlocked,
because those sessions deliver the required keys to their tasks.

Three keys are deliberately not `required = true`, each for a stated reason:

| Key | Why not required | What is required |
|-----|------------------|------------------|
| `database_url` | local and effigy resolve it from the committed non-secret `config/effigy.toml` overlay, so the dev loop needs no vault value | deployed environments must inject it as a real secret |
| `encryption_key` | may be absent with an explicit warning in local, effigy, and test | required in deployed environments; startup fails without it |
| provider credentials | SMTP, SES/AWS, Google OAuth, and object-store keys are conditional | required only once the matching backend or adapter is selected |

Effigy's `required` flag is a single boolean and cannot express those
conditions, so the condition is recorded in each declaration's `description`
and in `config/env.toml`. Marking them required would block the local
loop and claim unused providers are mandatory.

Bootstrap notes:
- `effigy bootstrap ...` clones the reference workspace and applies the
  repo-owned `[bootstrap]` contract
- setup starts the workspace container and runs one frozen root workspace
  install; there is no per-package install step
- this workspace uses released Underlay and Poodle versions (pinned in `effigy.toml`, `Cargo.toml` and the `package.json` files)
  dependencies; its Effigy bundle opts out of sibling catalogs, bootstrap
  children, and dependency sync
- add `--start` when you want it to launch the root `dev` stack after setup

## Development Setup

The reference template consumes Underlay from the released Git repository:

```json
"@inflatable-cookie/underlay": "git+ssh://git@github.com/inflatable-cookie/underlay.git#ts-v0.21.0",
"@inflatable-cookie/nightfire": ">=0.7.4 <0.8"
```

```toml
underlay-core = { git = "ssh://git@github.com/inflatable-cookie/underlay.git", tag = "rust-v0.21.0" }
# HTTPS, not ssh: Underlay's own workspace uses this URL, and Cargo builds two
# copies of nightfire when the two sources differ.
nightfire = { git = "https://github.com/inflatable-cookie/nightfire.git", tag = "v0.7.2" }
```

Nightfire resolves from the public npm registry in the range `>=0.7.4 <0.8`
(currently `0.7.4`). The Rust crate stays pinned to `v0.7.2`: Underlay uses
that tag and shares Nightfire types with this app, so a different tag will
not compile. The Rust code is the same in both `0.7.2` and `0.7.4`.
Poodle core/Svelte packages resolve from the public npm registry at `0.6.6`.

The Rust toolchain is pinned to `1.100.0` (with `rustfmt` and `clippy`) by the
root `rust-toolchain.toml`. `rust-version` in `apps/acme-api/Cargo.toml` sets the
matching MSRV for every workspace crate.

Release tags are the supported application dependency shape. Update them as
part of a deliberate dependency upgrade; package resolution does not link
sibling source checkouts.

## What's Included

### acme-api (Rust Backend)

Full-featured API server with:
- **Authentication**: JWT tokens, password auth, TOTP 2FA, passkeys, email verification
- **Session Management**: Token refresh, fingerprint validation, session listing/revocation
- **Database**: SQLx with migrations, connection pooling
- **Background Jobs**: Underlay jobs system integration
- **Email**: Template-based emails routed through SMTP and Mailpit in local dev
- **Media Library**: File uploads with versioning, deduplication, and blob storage
- **API Structure**: Explicit runtime, shared, front, and admin route families

Route families and their access posture:

| Family | Source | Paths | Posture |
|--------|--------|-------|---------|
| runtime | `routes/runtime.rs` | `/v1/health`, `/favicon.ico`, `/api/openapi.json`, `/api/docs` | unauthenticated, no CSRF, never requires `X-Api-Version` |
| shared | `routes/shared/router.rs` | `/v1/auth/*`, `/v1/account/*` | mixed bootstrap and authenticated; CSRF on cookie-backed mutations |
| front | `routes/front/router.rs` | `/v1/projects/*` | authenticated product-user routes |
| admin | `routes/admin/router.rs` | `/v1/admin/*` | `AdminUser` gate |

#### OpenAPI exposure

The OpenAPI document is served at `/api/openapi.json` with Swagger UI at
`/api/docs`. Both belong to the runtime family and are **exposed only in
development environments** — `main.rs` passes
`app_config.env.is_development()` into the router builder, so `staging`,
`production`, and any unrecognised environment name serve neither. Changing
that is a deployment policy decision, not a route change.

Business endpoints are path-versioned under `/v1/*`. This app has declared the
optional `X-Api-Version` header: the TypeScript client sends it on every
request and the server validates it across all three business families. Runtime
endpoints are exempt by contract.

Crate organization:
- `core` - Domain primitives, error types, UUID helpers
- `infra` - Configuration, logging, email setup
- `db` - Database pool, migrations, query functions
- `auth` - Authentication service, JWT handling, 2FA
- `domain` - Business logic (minimal example)
- `jobs` - Background job handlers
- `api` - HTTP handlers, routes, server setup

### acme-client (TypeScript)

API client library for frontend apps:
- Typed API commands (auth, account, health, media)
- Automatic token refresh with AuthManager
- HTTP client with request/response interceptors
- Cookie-based or in-memory token storage

### acme-admin (SvelteKit)

Admin dashboard frontend:
- Auth pages (login, forgot password)
- Account management (profile, password change, 2FA, passkeys)
- Protected route layout with auth guards
- Underlay UI Kit integration

### Admin Freshness + Conflict Contract

- Admin detail endpoints use `ETag` with `Cache-Control: private, no-cache, must-revalidate`.
- Admin detail GET requests support `If-None-Match` and can return `304`.
- Admin edit/update endpoints support `If-Match` optimistic concurrency and return `412` (`resource.precondition_failed`) on stale updates.
- Admin edit UIs reload latest server state on `412` and ask users to reapply edits.

### acme-front (SvelteKit)

Public-facing frontend:
- Landing page
- Auth integration ready
- SSR-compatible setup

## Quick Start (for Development)

Use the Effigy-owned path. The older raw Docker and localhost setup flow is not the supported bootstrap model for this workspace anymore.

### First clone from outside the repo

```bash
effigy bootstrap git@github.com:inflatable-cookie/underlay-reference.git
```

Add `--start` to launch dev after setup in an interactive terminal. For a
headless bring-up, bootstrap without `--start`, unlock the vault, then run
`effigy dev --headless`. Bootstrap initializes the local vault; see [Underlay
contract 024](https://github.com/inflatable-cookie/underlay/blob/main/docs/knowledge/contracts/024-new-app-bootstrap-and-bring-up.md)
for the canonical bring-up sequence.

### If the repo is already cloned

```bash
effigy workspace:js:prepare
effigy health
effigy validate
effigy secrets init # once, if the clone has no vault
effigy secrets unlock
effigy dev
```

`workspace:js:prepare` is the single frozen root workspace install. There is no
per-package install step. For a headless shell, provide the vault passphrase
through `EFFIGY_SECRET_PASSPHRASE` when initializing or unlocking the vault,
then run `effigy dev --headless`.

### Running the Application

```bash
# Hybrid (default): Postgres, Mailpit, DbGate and Silo in containers;
# API, jobs, front and admin on the host behind the gateway
effigy dev
effigy dev:hybrid:status
effigy dev:hybrid:logs
effigy dev:down

# Hybrid with production UI builds (builds front and admin before serving):
effigy dev:hybrid:release
effigy dev:hybrid:release:status
effigy dev:hybrid:release:logs
effigy dev:hybrid:release:down

# Whole stack inside one Linux workspace container (the previous default)
effigy dev:container

# Freshly emptied Postgres-only test-db stack: run acme-api/test:db against the
# disposable database (no listeners, no bucket), then tear it down. Runs beside
# a live `effigy dev` because it claims no `profile:api`
effigy dev:test
```

### Development URLs

| Service | URL |
|---------|-----|
| Front | https://acme.test |
| Admin | https://admin.acme.test |
| API | https://api.acme.test |
| pgweb | https://pgweb.acme.test |
| Mailpit | https://mailpit.acme.test |
| Silo Console | https://silo.acme.test |

Notes:
- `effigy dev` opens the bundle's hybrid TUI in a terminal. Without a TTY it
  refuses with exit 2 before starting or stopping anything and names
  `--headless` and `--detach`. `effigy dev --headless` follows the same run as
  text and stops the stack when it ends; `effigy dev --detach` returns once the
  run has started, not once the stack is ready, and `effigy dev stop` ends that
  run. `effigy dev:down` stops the run and the profile from anywhere, including
  beside a live `--headless` run, because `dev status`, `dev logs` and
  `dev stop` are `dev` runs too; `effigy dev:hybrid:tui status|logs|stop` reads
  and stops the run directly. `effigy dev --plan` still prints the plan and
  exits 0. It needs Effigy 0.18.3 or later (`effigy bootstrap:local`), with the
  shared gateway restarted after installing.
- Host processes need the host toolchains: Rust for the API/jobs and Bun for
  front/admin (`effigy workspace:js:prepare`).
- `effigy dev:container` is the previous whole-stack session: one `workspace`
  container running shell, API, jobs, front and admin.
- Linked worktrees get their own scoped hostnames (`acme-w<key>.test`), ports
  and data automatically.
- The two modes keep separate data: hybrid uses the
  `underlay-reference-dev-hybrid` volumes, container mode the
  `underlay-reference-dev` ones. Run one mode at a time; both claim the same
  hostnames.
- `effigy acme-api/migration:*` and `effigy state:local` run on the host against
  the hybrid database, so start `effigy dev` first.

### Error Logging Smoke Test

These tasks are provided by the Effigy `underlay` bundle, so this repo
does not carry its own error-reporting script.

After `acme-api` is running, run:

```bash
effigy smoke:error-logging
```

This triggers a forced `ApiError` at `POST /v1/dev/error-smoke` against `https://api.acme.test` (debug builds only), then verifies the latest `platform.error_log` row includes:
- `error_code`
- `message`
- `context.handler_context`

To measure current `handler_context` null-rate (default last 24h):

```bash
effigy metrics:error-log
```

To run the full validation sequence (route checks + smoke + null-rate metrics):

```bash
effigy validate:error-reporting
```

## Bootstrapping a New Project

A new app starts from a complete copy of this workspace — apps, packages,
`docs/`, `config/`, the root Effigy catalog and both lockfiles — with its Git
history discarded, then renames `acme` for the new product. Underlay owns that
procedure and the rules behind it, so this README points rather than restates:

- [templates/README.md](https://github.com/inflatable-cookie/underlay/blob/main/templates/README.md)
  is the copy, rename and pin-refresh quick start, including the rename
  checklist and lock regeneration
- [contract 024](https://github.com/inflatable-cookie/underlay/blob/main/docs/knowledge/contracts/024-new-app-bootstrap-and-bring-up.md)
  owns the single-repository workspace shape and the bring-up rules a consumer
  keeps

### Workspace wiring to update after the rename

These declarations belong to this repository, so they move with the new names:

- root `package.json`: `name` and the `workspaces` paths
- root `effigy.toml`: `catalog.alias`, plus the `[bundle.dirs]` and
  `[bundle.catalogs]` maps onto the renamed paths and catalogs
- root `effigy.toml` `[bundle]`: `host`, `project_name`, `workspace_subdir` and
  `databases`
- root `effigy.toml` `[bundle.profiles]`: the `test_task` selector
- each child `effigy.toml`: the `catalog.alias` its directory name changes
- `config/default.toml` and `config/effigy.toml`: `app.name` and
  `app.namespaces`, the `acme.test` dev hosts, the dev database and the media
  bucket
- `apps/acme-api/migrations/`: the `acme` SQL schema name
- one root `bun.lock`, regenerated at the root; never a child lockfile

When you need a different Underlay release, update the pin in every web manifest
and `apps/acme-api/Cargo.toml` workspace dependency, then regenerate the Bun and
Cargo locks narrowly.

## Environment Variables

Config is Underlay's canonical schema, loaded by `underlay-config`
([contract 031](https://github.com/inflatable-cookie/underlay/blob/ts-v0.21.0/docs/knowledge/contracts/031-config-and-secrets.md)).
Later layers win:

1. `config/default.toml` (committed, environment-neutral)
2. `config/<ENVIRONMENT>.toml` (required for deployed environments)
3. `config/local.toml` (personal overrides, gitignored; not read in `test` or
   when deployed)
4. environment variables (secrets and per-deployment wiring)

App-only settings live under `[acme_api.*]`. `.env` files are not read.

`config/env.toml` lists every key, its class and when it is required. It never
carries values. Check it with `effigy qa:env-authority`.

### Environment classes

`ENVIRONMENT` is required. It names the overlay and the behavior class; an
unrecognised name behaves as production.

| Class | Names | Posture |
|-------|-------|---------|
| Non-deployed | `local`, `effigy`, `test` | dev seeds, CORS origin mirroring and startup warnings are allowed |
| Deployed | `dev`, `staging`, `production` | fail closed: missing overlay, noop or loopback email, non-https or wildcard CORS, insecure cookies, CSRF off, secrets in files |

### Startup-critical

| Key | Required |
|-----|----------|
| `AUTH_JWT_PRIVATE_KEY`, `AUTH_JWT_PUBLIC_KEY` | everywhere; generate with `generate-jwt-env` |
| `DATABASE_URL` | deployed; `effigy` takes it from `config/effigy.toml` |
| `ENCRYPTION_KEY` | deployed; local-dev warns |

A deployed API also needs, in its overlay: `app.urls`, `web.cors`,
`services.email` (a real adapter and your own `default_from`),
`services.s3.bucket` (or `allow_noop = true`) and `auth.webauthn_rp_id`.

## Adding Your Domain

1. **Define entities** in `apps/acme-api/crates/domain/src/`
2. **Add database tables** in `apps/acme-api/migrations/`
3. **Create query functions** in `apps/acme-api/crates/db/src/`
4. **Add API routes** in `apps/acme-api/crates/api/src/routes/`
5. **Add client commands** in `packages/acme-client/src/commands/`
6. **Build UI** in `apps/acme-admin/` and `apps/acme-front/`

## Documentation

See the Underlay docs for detailed patterns:
- LLM Bootstrap Guide - step-by-step bootstrap rules
- Rust Backend Guide - API patterns
- TypeScript Client Guide - client patterns
- Admin Guide - admin frontend patterns
- Frontend Guide - public frontend patterns
