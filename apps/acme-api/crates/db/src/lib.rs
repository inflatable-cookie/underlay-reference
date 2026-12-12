//! Database wiring and helpers.
//!
//! This crate owns the Postgres connection pool and migration helpers.

pub mod account;
pub mod activity;
pub mod auth;
pub mod categories;
pub mod media;
mod pagination;
mod reorder_lock;
pub mod stats;
pub mod tasks;
pub mod users;

pub use underlay_db::DbConfig;

/// Convenience type alias for the shared database pool.
pub type DbPool = underlay_db::DbPool;

/// Resolve the database URL for local migration binaries.
///
/// Uses the same config stack as the app, so `DATABASE_URL` wins and the
/// `config/<ENVIRONMENT>.toml` overlay applies otherwise.
pub fn dev_database_url() -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
    let config = acme_infra::load_config(acme_infra::DB_TOOL_SERVICES)?;
    let database = DbConfig::from_section(&config.shared.services.postgres)?;
    Ok(database.database_url().to_owned())
}

// Main schema migrations live at `api/migrations` (repo root).
// This path is relative to `crates/db/src`.
pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");

/// Schemas to drop when resetting the dev database.
///
/// This list is app-owned (schema names are part of the app DB contract).
pub const DEV_RESET_SCHEMAS: &[&str] = &["public", "auth", "account", "platform", "media", "acme"];

/// Drop the app's local schemas and recreate the public schema.
pub async fn reset_dev_schemas(pool: &DbPool) -> Result<(), underlay_devtools::DevtoolError> {
    underlay_devtools::reset_schemas(pool, DEV_RESET_SCHEMAS, true, true).await
}

/// Create a new Postgres connection pool.
pub async fn create_pool(config: &DbConfig) -> Result<DbPool, sqlx::Error> {
    underlay_db::create_pool(config).await
}

/// Run all pending SQL migrations against the given pool.
pub async fn run_migrations(pool: &DbPool) -> Result<(), sqlx::migrate::MigrateError> {
    underlay_db::run_migrations(pool, &MIGRATOR).await
}

/// Run dev-only seed SQL (for local/dev environments).
///
/// Notes:
/// - Seeds are loaded from disk at runtime so they can be modified without recompiling.
/// - Do not rely on `SET search_path`; always fully qualify schema names.
/// - Avoid procedural SQL blocks with semicolons (e.g. `DO $$ ... $$`).
pub async fn run_dev_seeds(pool: &DbPool) -> Result<(), sqlx::Error> {
    let dev_seed_dir =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../migrations_dev");

    underlay_db::run_sql_dir(pool, dev_seed_dir).await
}
