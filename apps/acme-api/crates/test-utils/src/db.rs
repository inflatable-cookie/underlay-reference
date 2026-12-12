//! Test database setup and management.
//!
//! Provides utilities for creating isolated test database connections
//! and managing test data lifecycle.

use sqlx::PgPool;
use std::sync::OnceLock;

/// Shared runtime for synchronous tests that drive async handlers.
pub fn shared_runtime() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("build shared test runtime")
    })
}

/// An isolated database cloned from the migrated test template.
pub struct TestDb(underlay_testing::TestDatabase);

impl TestDb {
    pub fn pool(&self) -> &PgPool {
        self.0.pool()
    }
    pub fn pool_clone(&self) -> PgPool {
        self.0.pool().clone()
    }
    pub async fn cleanup(&self) {
        self.0.cleanup().await.expect("drop test database");
    }
}

impl AsRef<PgPool> for TestDb {
    fn as_ref(&self) -> &PgPool {
        self.pool()
    }
}

/// Create a per-test database on the disposable profile's Postgres server.
pub async fn setup_test_db() -> TestDb {
    let postgres = &crate::config::test_config().shared.services.postgres;
    let url = postgres
        .test_url
        .as_ref()
        .or(postgres.url.as_ref())
        .expect("DATABASE_URL or TEST_DATABASE_URL must be set for tests");
    static SERVER: OnceLock<underlay_testing::TestDbServer> = OnceLock::new();
    let server = SERVER.get_or_init(|| {
        underlay_testing::TestDbServer::from_url(url.expose()).expect("invalid test database URL")
    });
    TestDb(
        server
            .create_database(&acme_db::MIGRATOR)
            .await
            .expect("create test database"),
    )
}

/// Run a database transaction that rolls back after the test.
///
/// This is useful for tests that modify data but should not
/// persist changes between tests.
///
/// # Example
///
/// ```ignore
/// use acme_test_utils::db::run_in_transaction;
///
/// #[tokio::test]
/// async fn test_with_rollback() {
///     let db = setup_test_db().await;
///
///     run_in_transaction(db.pool(), |tx| async move {
///         // All changes here will be rolled back
///         sqlx::query("INSERT INTO ...")
///             .execute(&mut *tx)
///             .await?;
///         Ok(())
///     }).await;
/// }
/// ```
pub async fn run_in_transaction<F, Fut, T>(pool: &PgPool, f: F) -> Result<T, sqlx::Error>
where
    F: FnOnce(sqlx::Transaction<'_, sqlx::Postgres>) -> Fut,
    Fut: std::future::Future<Output = Result<T, sqlx::Error>>,
{
    let tx = pool.begin().await?;
    let result = f(tx).await;
    // Transaction is automatically rolled back when dropped without commit
    result
}

#[cfg(test)]
#[path = "tests/db_tests.rs"]
mod tests;
