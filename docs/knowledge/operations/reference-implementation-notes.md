# Underlay Reference Implementation Notes

This document keeps detailed reference information that was previously duplicated across `AGENTS.md` files.

Use this as a lookup when implementing or copying patterns from the Acme reference apps.

## Package map

- `apps/acme-api/` — Rust backend (API + jobs)
- `packages/acme-client/` — typed TypeScript API client
- `apps/acme-admin/` — SvelteKit admin app
- `apps/acme-front/` — SvelteKit public app
- `packages/acme-ui/` — shared UI package

## Host Rust commands

Every ordinary local host Rust route in this workspace uses Oxide; the managed
block in the root `AGENTS.md` is the command rule. `acme-api` declares
`task_defaults.run_in = "host"`, and its API, jobs, build, check, clippy, fmt,
`rust` test suite, `test:db` and `migration:*` selectors all run Rust through
`oxide`. Keep Cargo only where Cargo is the subject: `build.rs` `cargo:`
directives, true CI/guest recipes, Cargo-subject fixtures and historical
records.

- The bundle's `hybrid:exec` names the *hybrid profile*, not a guest. That task
  is `run_in = "host"` and its script `os.execvpe`s the given command with the
  profile environment. `state:local` delegates to `acme-api/migration:reset`.
  One `hybrid:exec` runs `migrate_dev_db reset`, which drops and recreates
  the local schema, runs all migrations, and applies the dev overlay.
- There is no per-selector `:cargo` escape or plain-`cargo` twin. The operator
  escape is `EFFIGY_OXIDE_ESCAPE=cargo` or Cargo by hand.
- Oxide owns build output placement, so selectors pass no `--target-dir`.
- For a Cargo-running tool, `oxide exec -- <tool>` replaces an inherited
  `CARGO_TARGET_DIR` with `<workspace>/target`. Only a target directory set
  by the tool for its own Cargo child survives, via that child's environment
  or an inner Cargo `--target-dir` argument (Oxide contract correction at
  `5222f9e`, 2026-10-25). Do not assume an outer environment variable is kept.
- `test:db` keeps its disposable-profile precondition refusal before
  `oxide test`, so the environment guard still fails closed.

The workspace manifest owns the shared Tokio, Underlay HTTP, storage, and DB
feature sets. The API, jobs, and database tool commands select one binary with
`--workspace --bin` to share workspace dependency resolution.
`acme-db/test-faults` remains a compile-time feature. The API
enables it through a dev-dependency for its composition tests. Normal package
and workspace builds leave it disabled.

## Scratch

Use a unique scratch directory under `AGENTS_SCRATCH_DIR` from
`.agents.local.env` when set; otherwise use system temp via `mktemp -d`.
Delete only scratch your own checks created, and leave unknown state alone.

## acme-api details

### Crate organization

- `crates/core` — primitives and shared types
- `crates/infra` — configuration, logging, email setup
- `crates/db` — database access and migrations integration
- `crates/auth` — authentication logic
- `crates/domain` — business/domain logic
- `crates/jobs` — background job handlers
- `crates/api` — HTTP routes and server wiring

### Key files

- `apps/acme-api/crates/api/src/main.rs`
- `apps/acme-api/crates/jobs/src/main.rs`
- `apps/acme-api/crates/infra/src/config.rs`
- `apps/acme-api/migrations/`

### HTTP freshness contract (admin detail/edit flows)

- Detail GET endpoints should emit:
  - `ETag`
  - `Cache-Control: private, no-cache, must-revalidate`
- Detail GET endpoints should support `If-None-Match` and return `304` when unchanged.
- Editable admin details emit a strong version ETag. The update takes it in `If-Match` and returns `412` with code `resource.precondition_failed` on mismatch.
- Successful updates should return fresh payload + fresh `ETag` + admin cache-control header.

### Bounded reads and OpenAPI exposure

The operator's 2026-10-10 ruling permits scoped remediation of the retained
consumer security findings under these constraints:

- List reads use deterministic bounded pages or batches. Update affected API,
  typed client and UI contracts together when the response shape changes.
- Callers that require complete results, including media reconciliation,
  traverse every batch. An arbitrary limit must not silently discard rows or
  required usage edges.
- OpenAPI and Swagger mounts derive their development-only gate from the
  existing environment authority. Staging, production and unknown environments
  must expose neither; inspect tooling callers as well as the runtime entry.
- Keep the released Underlay checker and coherent immutable dependency pins.
  Resolve findings without broad skips, allowances or a duplicated checker.
- Shared Underlay API changes, a new release, a new retention or resource-cap
  policy, and broader migrations require a separate ruling.

### Isolated database validation

PostgreSQL test servers run in disposable owned containers, not as host builds
or host services. This is the operator's 2026-10-10 ruling. An unavailable
container runtime is a fixture prerequisite to resolve; it does not authorize
a host PostgreSQL substitute. Use fresh test data and preserve the operator's
database, containers and configuration.

Rust DB integration tests use Rust's ignored-test status with the reason
`requires disposable Postgres; run effigy dev:test`. The `dev:test` selector
includes ignored tests in its disposable Postgres profile: the root
`effigy.toml` sets `[bundle.profiles] test_services = "postgres"`, so
`dev:test` wipes and starts only the `test-db` Postgres environment. That
environment publishes `DATABASE_URL` only: no listeners, no Mailpit, DbGate or
object store, and no bucket bootstrap. Each test creates its own database from
`acme_db::MIGRATOR`, so an empty server with no migrations applied is what the
suite expects, and no API listener or migrate step is needed. Because the
Postgres-only profile holds no `profile:api`, `dev:test` runs beside a live
`dev:hybrid`; the full `test` profile's API would be refused there with exit
75. Missing database configuration fails those tests instead of returning early
as a pass. Each DB test clones a migrated Underlay template into its own
database and explicitly cleans it up. The suite runs with the default test
thread count, then a name-filtered pass runs the ignored `clear_test_templates`
test in the same test graph. That test verifies that no test databases remain
and clears the external server's cached templates. Both passes require the
disposable test profile. Run ignored DB tests only through `effigy dev:test`; a
bare `--include-ignored` test run can execute `clear_test_templates` alongside
the DB suite.
The template is shared across test processes by migration fingerprint and role.

The Rust test profile optimizes Argon2 code generation so auth integration
tests can use the configured memory, iteration and parallelism settings.

Reorder race tests use a dedicated writer connection and wait for Postgres
to report the advisory lock dependency before releasing a held reorder.
They share the `api_tests` integration harness with the HTTP tests. Filter
that harness on `reorder_membership` to run just the reorder cases.

### Reorder conflict recovery (canonical-order lists only)

- Canonical manual-order entities support reorder:
  - projects
  - categories
  - tasks within a project
- Non-canonical list views are intentionally non-reorderable:
  - labels (name-scoped list)
  - date-sorted/computed feeds (activity, jobs, logs, dashboard aggregates)
- Reorder endpoints should return `409` with stable conflict message and context keys:
  - `added_ids: string[]`
  - `removed_ids: string[]`
- Admin reorder UIs should wire `ReorderableList` `onsubmiterror` to app-local recovery:
  - parse conflict payload (`extractReorderConflict`)
  - apply pending-state merge/remove (`applyReorderConflict`)
  - keep reorder mode active; user reviews and explicitly saves again.

### Auth security alerting contract (failed-login + lockout pressure)

- Use shared Underlay primitives from `underlay-db` (`security-alerts` feature):
  - `load_ip_signal_counts(...)`
  - `evaluate_alerts(...)`
  - `has_recent_alert(...)`
  - `insert_alert_event(...)`
- Persist alert events in `auth.security_alert_events` with indexes on `created_at` and `(alert_type, ip_address, created_at)`.
- Config defaults (`[auth]` in `config/default.toml`):
  - `security_alert_window_secs = 600`
  - `security_alert_cooldown_secs = 1800`
  - `security_alert_failed_attempts_threshold = 20`
  - `security_alert_distinct_users_threshold = 5`
  - `security_alert_lockouts_threshold = 3`
- Failed-login and lockout-denied attempts should both contribute to `auth.login_attempts` signals.
- For each emitted alert:
  - write structured `warn!` log
  - append audit log event (`action = "auth.security_alert_emitted"`, `resource_type = "security_alert_event"`).

## acme-client details

### Main areas

- `packages/acme-client/src/commands/` — command modules per domain
- `packages/acme-client/src/types/` — transport and domain DTOs
- `packages/acme-client/src/utils/http-client.ts` — request/response mechanics
- `packages/acme-client/src/index.ts` — public exports

### Client boundary rules

- Keep client code transport-focused and reusable.
- Keep command behavior typed and predictable.
- Avoid app-specific UI concerns in the shared client package.
- For admin edit entities, provide `get*WithEtag` and `update*WithEtag(..., { ifMatch })` helpers while keeping legacy wrappers that return `.data`.

## acme-ui details

### Nightfire block-module reference pattern

Use the task notes / project description block family as the canonical reference:

- TS block-family source:
  - `packages/acme-ui/src/nightfire/notes/registrations.ts`
- TS thin registration entrypoints:
  - `packages/acme-ui/src/nightfire/notes/editor.ts`
  - `packages/acme-ui/src/nightfire/notes/render.ts`
  - `packages/acme-ui/src/nightfire/notes/validation.ts`
  - `packages/acme-ui/src/nightfire/project-description/editor.ts`
  - `packages/acme-ui/src/nightfire/project-description/render.ts`
  - `packages/acme-ui/src/nightfire/project-description/validation.ts`

What this pattern demonstrates:

- one block-family source owns schema ids, block labels, validators, editors, and renderers
- package entrypoints stay stable:
  - `@acme/ui/editor`
  - `@acme/ui/render`
  - `@acme/ui/validation`
- multiple Nightfire fields can assemble from the same block-family source with different schema ids and labels

For new block families, copy this shape instead of creating separate editor/render/validation lists by hand.

## acme-admin details

Unit tests run in Node. Component test files declare `@vitest-environment jsdom`
and import `tests/setup.ts` to install browser mocks and cleanup hooks.

### Main areas

- `apps/acme-admin/src/routes/(app)/` — protected admin routes
- `apps/acme-admin/src/routes/(auth)/` — unauthenticated routes
- `apps/acme-admin/src/lib/` — shared stores/components/helpers

### Page patterns

- Prefer Underlay components and patterns over one-off UI implementations.
- Keep page-level data loading close to route boundaries.
- For edit forms of canonical entities, track current ETag, send `If-Match` on save, and on `412` reload latest values and prompt users to reapply edits.

## acme-front details

### Main areas

- `apps/acme-front/src/routes/` — public-facing pages
- `apps/acme-front/src/lib/` — shared site code
- `apps/acme-front/src/hooks.server.ts` and `hooks.client.ts` — runtime setup

### Frontend patterns

- Keep public routes lightweight and SEO-aware.
- Use protected route groups only where needed.

## Structured content reference pattern

### Nightfire + media usage integration

Use these files as the canonical Rust-side reference:

- app-level Nightfire glue:
  - `apps/acme-api/crates/api/src/nightfire/mod.rs`
- block/media module set:
  - `apps/acme-api/crates/api/src/nightfire/notes.rs`
- structured field route helpers:
  - `apps/acme-api/crates/api/src/routes/project_description.rs`
  - `apps/acme-api/crates/api/src/routes/admin/tasks.rs`

What this pattern demonstrates:

- prepare once:
  - ensure block ids
  - serialize exact Nightfire JSON
- persist the JSON field unchanged
- sync locator-aware media usage through the registry-backed extractor
- clear usage for a batch of owners in one statement when a route removes many
  records at once (`media::clear_media_usage_edges_for_owners`), rather than
  syncing each owner separately
- keep block/media registrations together in the app-level Nightfire module set

Reference fields already using this pattern:

- `project.description`
- `task.notes`

For future structured fields, extend the Nightfire module set first. Do not re-implement `ensure ids -> serialize -> sync/clear` inside each route.

## Common implementation tasks

### Add API endpoint

1. Add DTOs in `apps/acme-api/crates/api/src/dto/`.
2. Add route handler in `apps/acme-api/crates/api/src/routes/`.
3. Register route module in route wiring.
4. Add client command in `packages/acme-client/src/commands/`.
5. Export command and related types from `packages/acme-client/src/index.ts`.

### Add database table

1. Add migration in `apps/acme-api/migrations/`.
2. Add query functions in `apps/acme-api/crates/db/src/`.
3. Re-export query module from `apps/acme-api/crates/db/src/lib.rs`.

### Add admin page

1. Add route in `apps/acme-admin/src/routes/(app)/`.
2. Add navigation entry in `apps/acme-admin/src/lib/ui/AdminNavList.svelte`.
3. Prefer shared Underlay page/layout components.

## Consumer security conformance

Run `effigy qa:security` for the released `underlay-consumer-security`
checker. `effigy qa:conformance` includes this check alongside workspace-shape
and env-authority checks. The checker covers static patterns for fail-closed
environment defaults, database error helpers, development-only OpenAPI mounts
and seeds, HTML and SVG sanitization, served CSP, tracked secret files, TOTP
cipher use, canonical sessions and refresh checks, role hierarchy, batched
reorder and row reads, bounded list queries, detail-page fan-out, canonical
CORS, and frontend build environment reads.

The checks are source analysis, not proof of all runtime security behavior.
They distinguish query-local bounds and documented bounded-read allowances
from unbounded reads, and require development-only gates for OpenAPI mounts.
A passing result covers only the checks that ran; an all-skipped run exits 2
and reports that coverage was not assessed.

Front and admin are static SPAs (`ssr = false`, `prerender = true`) with no
server, so their `hooks.server.ts` sets no CSP header. The script policy is
`kit.csp` in each app's `vite.config.ts`, which SvelteKit emits as a meta tag
with hashes for the prerendered bootstrap. Each `static/_headers` keeps only
`frame-ancestors 'none'` and the other security headers, because a meta policy
cannot carry `frame-ancestors` and both policies apply.

Reference's live project/task and admin child-list routes use Underlay's
`page`/`limit` request and `{ data, total, has_more }` response. Each query
caps a page at 100 rows and adds the row ID after its user-visible sort keys,
so equal sort values have a stable boundary. The typed client walks every page
for front project/task lists, passkeys, and media version/usage detail views;
the admin sessions tab requests its selected page directly.

Auth/session and internal media/task collection reads keep their complete-set
semantics by fetching batches of at most 100 rows in a repeatable-read
transaction. Their orderings include a unique ID tie-breaker. In particular,
media reconciliation traverses every usage-edge batch before applying its
set-diff; it does not treat one batch as the full owner state.

The runtime router takes the environment `ConfigLoader` resolved (including the
legacy `ACME_ENV` name) and mounts OpenAPI only for a development environment.
Unknown names resolve to production; an unset `ENVIRONMENT` stops startup. There
is no router entry point that reads the environment itself.

## Public config generation

Both `generate-public-config.ts` scripts call `generatePublicConfig` from
`@inflatable-cookie/underlay/config`, so they load the same stack and env
bindings as the API. They need `ENVIRONMENT` (Effigy selectors supply `effigy`);
a deployed build also needs that environment's overlay.

Tests do not use the generated file. Each app commits
`src/lib/config/public-api.generated-stub.ts` with fixed non-secret values
(URLs mirroring `config/effigy.toml`, `apiVersion` from
`config/default.toml`). Under Vitest — gated on the `VITEST` env var, the
`test` mode, and the `serve` command — each `vite.config.ts` loads the stub
for its own CSP values and redirects app-code imports of the generated module
to it, because Vite's
`resolve.alias` skips the relative specifier `public-api.ts` uses. A test run
therefore needs no `ENVIRONMENT`, vault secret, or prior generation, and
never writes `public-api.generated.ts`, so the file dev and build load stays
untouched and parallel suites cannot clash over it. The `test` overlay still
generates `null` public values and must not be used to generate this file.
Keep the stub in step when the overlays change; a guard test in each app
asserts that tests see the stub (`environment: "test"`) even when a generated
file is on disk.

## Validation quick commands

The bundle delegates root `health`, `validate` and `qa` to the corresponding
catalog selectors. The root `effigy.toml` sets `[bundle.checks] parallel = true`,
so root `health` and `validate` run the `client`, `ui`, `admin` and `front`
catalogs in one parallel step after the docs and API checks, and the bundle `qa`
runs each of them once, through `validate`. Package `validate` includes the
package `health` check for docs, client, ui, admin and front, so `qa` runs
`acme-docs/health` and `acme-api/health` directly and then root `validate`; the
web packages generate public config and run `svelte-check` once per invocation.
Admin and front production builds run in `effigy acme-admin/qa` and
`effigy acme-front/qa`, respectively, after their checks. Root `qa` currently
uses root `validate` rather than package `qa`, so run both package QA selectors
when production build coverage is needed.
A failing member fails its step and the root task. API health runs before
validate because its formatting-plus-`oxide check` pair is not part of API
`validate`. There is no consumer `qa` override (underlay-reference#36); the
bundle owns root QA composition.
API health checks formatting and types. API validation runs Clippy
with all workspace targets and warnings denied, then `oxide test --workspace`
to build and run the unit, integration, binary target, and doc tests. It
finishes with the formatting check. Run `effigy dev:test` for the suite with
database-backed tests enabled in its disposable profile.

```bash
# Workspace baseline
effigy health
effigy validate

# One frozen root install for the JavaScript workspace
effigy workspace:js:prepare

# Docs rollout checks
effigy acme-docs/validate

# Package baselines (catalog-qualified selectors from the workspace root)
effigy acme-api/validate
effigy acme-client/validate
effigy acme-admin/validate
effigy acme-front/validate
effigy acme-ui/validate

# Production web builds and their checks
effigy acme-admin/qa
effigy acme-front/qa

# Workspace shape conformance
effigy qa:workspace-shape
```

### Underlay deployment

Rust `rust-v0.21.5` and TypeScript `ts-v0.21.5` share config contract 3.0.
The acme-client clears its cached CSRF token after a 401 or
`403 auth.csrf.invalid`, so Underlay's one retry of a CSRF-refused refresh
fetches a fresh token. Other 403 responses keep the cached token.
The deprecated `PUBLIC_*` URL bridge is gone, leaving
`app.urls.api_base_url` as the only API base URL source; the Effigy dev
profiles still export `EFFIGY_PROFILE_API_PUBLIC_URL` for it.
Transaction pooling must use a positive statement cache capacity or leave it
unset. During a rolling upgrade to Underlay 0.15, old and new security-alert cooldown lock keys
are different, so instances on different versions can emit duplicate alerts
until the rollout completes. Coordinate the rollout or tolerate that window.

Project, category and task membership changes take the Underlay reorder lock
in a Read Committed transaction. Task writes that know their parent
project lock just that project's scope (`lock_reorder_scope_in_tx` for one
parent, `lock_reorder_scopes_in_tx` for batches and project deletion
cascades, which lock the deleted project's task scope alongside the
project's own whole-table lock), so writes to different projects stop
serialising. Projects and categories reorder in the global scope, so their
writers keep the whole-table lock; a future task move must coordinate both
source and destination scopes in a consistent order. There is no task move
or task restore operation in this reference app today.
