# Architecture Overview

The Acme reference implementation demonstrates a complete Underlay-based application with a Rust backend, TypeScript API client, and SvelteKit frontends.

## System Architecture

```
┌─────────────────────────────────────────────────────────────────────────┐
│                              Frontends                                   │
│  ┌─────────────────────┐              ┌─────────────────────┐           │
│  │    acme-admin       │              │    acme-front       │           │
│  │    (SvelteKit)      │              │    (SvelteKit)      │           │
│  │    Port: 40012      │              │    Port: 40013      │           │
│  └──────────┬──────────┘              └──────────┬──────────┘           │
│             │                                    │                       │
│             └────────────────┬───────────────────┘                       │
│                              │                                           │
│                    ┌─────────┴─────────┐                                │
│                    │   acme-client     │                                │
│                    │   (TypeScript)    │                                │
│                    └─────────┬─────────┘                                │
└──────────────────────────────┼──────────────────────────────────────────┘
                               │ HTTP/JSON
                               ▼
┌─────────────────────────────────────────────────────────────────────────┐
│                           acme-api (Rust)                                │
│                            Port: 40011                                   │
│  ┌─────────────────────────────────────────────────────────────────┐    │
│  │                        API Layer                                 │    │
│  │  ┌─────────┐ ┌─────────┐ ┌─────────┐ ┌─────────┐ ┌─────────┐   │    │
│  │  │  Auth   │ │ Account │ │  Admin  │ │  Media  │ │  Tasks  │   │    │
│  │  │ Routes  │ │ Routes  │ │ Routes  │ │ Routes  │ │ Routes  │   │    │
│  │  └────┬────┘ └────┬────┘ └────┬────┘ └────┬────┘ └────┬────┘   │    │
│  │       └───────────┴───────────┴───────────┴───────────┘        │    │
│  └───────────────────────────────┬─────────────────────────────────┘    │
│                                  │                                       │
│  ┌───────────────────────────────┴─────────────────────────────────┐    │
│  │                     Service Layer                                │    │
│  │  ┌─────────────┐ ┌─────────────┐ ┌─────────────┐                │    │
│  │  │   Auth      │ │   Media     │ │  Activity   │                │    │
│  │  │  Service    │ │  Service    │ │   Logger    │                │    │
│  │  └──────┬──────┘ └──────┬──────┘ └──────┬──────┘                │    │
│  │         └───────────────┴───────────────┘                        │    │
│  └─────────────────────────┬────────────────────────────────────────┘    │
│                            │                                             │
│  ┌─────────────────────────┴────────────────────────────────────────┐    │
│  │                    Database Layer (acme-db)                       │    │
│  │  ┌─────────┐ ┌─────────┐ ┌─────────┐ ┌─────────┐ ┌─────────┐    │    │
│  │  │  Auth   │ │  Tasks  │ │  Media  │ │Activity │ │  Stats  │    │    │
│  │  │Queries  │ │Queries  │ │Queries  │ │Queries  │ │Queries  │    │    │
│  │  └─────────┘ └─────────┘ └─────────┘ └─────────┘ └─────────┘    │    │
│  └──────────────────────────────────────────────────────────────────┘    │
└──────────────────────────────────────────────────────────────────────────┘
         │                        │                        │
         ▼                        ▼                        ▼
┌─────────────────┐     ┌─────────────────┐     ┌─────────────────┐
│   PostgreSQL    │     │   Blob Storage  │     │   Job Queue     │
│   (Database)    │     │  (Silo/S3)      │     │  (PostgreSQL)   │
└─────────────────┘     └─────────────────┘     └─────────────────┘
```

## Project Structure

```
underlay-reference/
├── apps/
│   ├── acme-api/          # Rust backend (app-local Cargo workspace)
│   │   ├── crates/
│   │   │   ├── api/       # HTTP handlers, route families, server
│   │   │   ├── auth/      # Authentication service
│   │   │   ├── core/      # Domain primitives, errors
│   │   │   ├── db/        # Database queries, migrations
│   │   │   ├── domain/    # Business logic entities
│   │   │   ├── infra/     # Configuration, logging
│   │   │   ├── jobs/      # Background job handlers
│   │   │   └── test-utils/# Test fixtures, helpers
│   │   └── migrations/    # SQL migrations
│   │
│   ├── acme-admin/        # Admin SvelteKit app
│   │   ├── src/
│   │   │   ├── lib/       # Components, stores, utils
│   │   │   └── routes/    # SvelteKit routes
│   │   └── tests/         # Vitest tests
│   │
│   └── acme-front/        # Public SvelteKit app
│       ├── src/
│       │   ├── lib/       # Components, stores, utils
│       │   └── routes/    # SvelteKit routes
│       └── tests/         # Vitest tests
│
├── packages/
│   ├── acme-client/       # TypeScript API client
│   │   ├── src/
│   │   │   ├── commands/  # API command functions
│   │   │   ├── types/     # TypeScript interfaces
│   │   │   └── utils/     # Client utilities
│   │   └── package.json
│   │
│   └── acme-ui/           # Shared UI package
│
├── docs/                  # Documentation authority
│   ├── knowledge/         # Current truth, one owner per fact
│   └── scripts/           # Effigy Rhai rollout-check helpers
│
├── config/                # Workspace-root config stack
├── package.json           # Root Bun workspace manifest
├── bun.lock               # One root lockfile
└── effigy.toml            # Bundle-backed local dev entrypoint
```

The JavaScript workspace members are `apps/acme-admin`, `apps/acme-front`,
`packages/acme-client`, and `packages/acme-ui`. `apps/acme-api` is Rust-only and
keeps its Cargo workspace app-local. Underlay and Poodle arrive as released
application dependencies. The Effigy bundle opts out of sibling catalogs and
bootstrap children for this consumer.

## Technology Stack

### Backend (acme-api)

| Technology | Purpose |
|------------|---------|
| Rust | Systems programming language |
| Axum | Web framework |
| SQLx | Database toolkit (compile-time checked queries) |
| PostgreSQL | Primary database |
| Underlay crates | Auth, jobs, blob storage, etc. |

### Frontend (acme-admin, acme-front)

| Technology | Purpose |
|------------|---------|
| SvelteKit | Full-stack framework |
| Svelte 5 | UI framework with runes |
| TypeScript | Type-safe JavaScript |
| Vite | Build tool |
| Underlay components | Shared UI components |

### API Client (acme-client)

| Technology | Purpose |
|------------|---------|
| TypeScript | Type-safe API calls |
| Fetch API | HTTP requests |

## Key Patterns

### Authentication Flow

See [001-authentication.md](./001-authentication.md) for detailed auth patterns.

- JWT access tokens (short-lived, 15 minutes)
- Refresh tokens (longer-lived, 30 days)
- Session management with fingerprint validation
- Optional 2FA (TOTP, passkeys)

### Media Library

See [002-media-library.md](./002-media-library.md) for media patterns.

- Versioned uploads with blob storage
- Client-side deduplication via SHA-256
- Automatic thumbnail generation
- Soft delete with retention

### Domain Patterns

See [003-domain-patterns.md](./003-domain-patterns.md) for CRUD patterns.

- Soft delete with `deleted_at` timestamps
- Manual ordering with `weight` columns
- Batch operations for bulk actions
- Activity logging for audit trails

## Development Workflow

### Starting Development

```bash
effigy workspace:js:prepare
effigy health
effigy validate
effigy dev
```

`workspace:js:prepare` runs one frozen root workspace install
(`bun install --frozen-lockfile`). There is no per-package install step.

### Running Tests

```bash
# Inspect the resolved plan first
effigy test --plan

# Whole workspace
effigy test

# One target
effigy acme-api/test
effigy acme-admin/test
effigy acme-front/test
effigy acme-client/test
```

### Database Migrations

```bash
effigy state:local
effigy acme-api/migration:apply
effigy acme-api/migration:reset
```

Root `state:local` delegates to the API package's `migration:reset`, which
resets the local schema, applies every migration, and loads the dev overlay.

## Configuration

### Layered Configuration

`underlay-config` loads Underlay's canonical schema (contract 031). Later layers
win:

1. `config/default.toml` (workspace root, committed, environment-neutral)
2. `config/<ENVIRONMENT>.toml` (required when deployed)
3. `config/local.toml` (optional personal overrides; not read in `test` or when
   deployed)
4. environment variables

`crates/infra/src/config.rs` declares the one app table, `[acme_api]`, and its
env keys (`AcmeSection`). Nothing else reads the environment.

`config/env.toml` is the env and secret authority. There is no `.env` file.

Startup-critical, required in every environment:
- `AUTH_JWT_PRIVATE_KEY` - JWT signing key
- `AUTH_JWT_PUBLIC_KEY` - JWT verification key

Startup-critical, but conditional:
- `DATABASE_URL` - required as an injected secret when deployed; `effigy` takes
  it from `config/effigy.toml`
- `ENCRYPTION_KEY` - required when deployed; may be absent with a warning in
  `local`, `effigy` and `test`

### Environment Classes

`ENVIRONMENT` is required and names both the behavior class and the overlay.
`local`, `effigy` and `test` are the non-deployed set. `dev`, `staging` and
`production` are deployed. An unrecognised name behaves as production.

Deployed startup reports every unsafe setting at once and exits.

### Route Families And Access Model

`crates/api/src/routes/` exposes four explicit family builders merged by one
root builder. Family ownership is visible in the source layout; public paths
are unchanged by it.

| Family | Builder | Auth | CSRF | `X-Api-Version` |
|--------|---------|------|------|-----------------|
| runtime | `routes/runtime.rs` | none | none | exempt |
| shared | `routes/shared/router.rs` | bootstrap or `AuthenticatedUser` | on cookie mutations | required |
| front | `routes/front/router.rs` | `AuthenticatedUser` | on cookie mutations | required |
| admin | `routes/admin/router.rs` | `AdminUser` | on cookie mutations | required |

Cross-cutting policy lives in `routes/middleware.rs` and is layered above the
merged router, so it applies uniformly rather than per family.

Path versioning under `/v1/*` is the baseline. This app has additionally
declared the optional `X-Api-Version` header — the TypeScript client sends it
on every request — so the server applies it consistently across all three
business families. Runtime endpoints are exempt by contract even when they sit
under `/v1`.

### Client IP And Proxy Trust

Client IP used as policy input — auth fingerprints, lockout, rate limiting,
audit — comes from Underlay's peer-aware `RequestContext`, resolved once per
request. Handlers never parse forwarding headers.

`server.trusted_proxy` (or `TRUSTED_PROXY`) declares the deployment topology.
The default, `none`, trusts no forwarding header and uses the socket peer; an
unrecognised value stops startup. A header is honoured only because the declared topology says a
trusted proxy sets it, never because the header is present.

### Adapter Selection

| Setting | Env override | Values |
|---------|--------------|--------|
| `services.s3.bucket` | `BLOB_S3_BUCKET` | no bucket discards uploads; deployed needs `ALLOW_NOOP_BLOB` for that |
| `services.email.adapter` | `EMAIL_ADAPTER` | `noop` or `smtp` (`ses` is not wired) |
| `acme_api.rate_limit.backend` | `RATE_LIMIT_BACKEND` | `memory` or `redis` |

### Dev Media Bucket

- The Effigy bundle provisions the dev bucket: `<project_name without
  -dev>-media`, public-read, with the browser-upload CORS rule.
- `bundle.project_name = "underlay-reference-dev"`, so the bucket is
  `underlay-reference-media`. `config/effigy.toml` must name exactly that in
  `services.s3.bucket` and `public_base_url`; a different name makes the app
  reconcile a second bucket with no CORS rule.
- Underlay 0.13 binds `EFFIGY_PROFILE_S3_ENDPOINT` and
  `EFFIGY_PROFILE_S3_PUBLIC_URL`, not the bucket name, so the name stays
  literal and follows `project_name` by hand.
- The bundle provisions dev only. Under `effigy` the app does not create the
  bucket at startup: it probes it read-only, because a bucket the app created
  would carry no CORS rule, and a missing bucket logs a warning instead of
  being silently made. Every other environment keeps the app's startup
  reconcile, which creates and policies the declared bucket and stops a
  deployed API that cannot reach it.

## Deployment

For production deployment:

1. Build the API: `oxide build --release`
2. Build frontends: `bun run build` in each frontend
3. Add `config/production.toml` and inject the secrets from `config/env.toml`
4. Set up PostgreSQL and blob storage
5. Run migrations before starting the API
6. Deploy behind a reverse proxy (nginx, Caddy)

See each project's README for specific deployment instructions.
