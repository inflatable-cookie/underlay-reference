use super::*;
use crate::db::setup_test_db;
use crate::fixtures::{create_test_project, create_test_task, create_test_user};
use sqlx::postgres::PgConnectOptions;
use sqlx::{AssertSqlSafe, Connection, PgConnection};
use underlay_db::SqlIdentifier;

#[tokio::test]
#[ignore = "requires disposable Postgres; run effigy dev:test"]
// Keep this name in sync with the fully qualified filters in dev:test.
async fn clear_test_templates() {
    // The Effigy task has the same guard, but keep this destructive test safe
    // when invoked directly with a Rust test filter.
    let profile_database = std::env::var("EFFIGY_PROFILE_DATABASE").unwrap_or_default();
    let front_declared = std::env::var("EFFIGY_PROFILE_FRONT_DECLARED").unwrap_or_default();
    assert_eq!(
        profile_database, "acme",
        "requires the disposable test profile"
    );
    assert!(
        front_declared
            .strip_prefix("test.")
            .is_some_and(|declared| !declared.is_empty()),
        "requires the disposable test profile"
    );

    let postgres = &crate::test_config().shared.services.postgres;
    let url = postgres
        .test_url
        .as_ref()
        .or(postgres.url.as_ref())
        .expect("test database URL required");
    let options: PgConnectOptions = url.expose().parse().expect("valid test database URL");
    let mut conn = PgConnection::connect_with(&options.database("postgres"))
        .await
        .expect("connect to disposable Postgres server");
    let remaining: Vec<String> = sqlx::query_scalar(
        "SELECT datname::text FROM pg_database WHERE datname ~ '^underlay_test_[0-9a-f]{32}$' AND pg_get_userbyid(datdba) = current_user ORDER BY datname",
    )
    .fetch_all(&mut conn)
    .await
    .expect("list leftover test databases");

    // A panicking test cannot call async cleanup. Remove its databases from
    // the disposable profile, but still fail the suite so the leak is visible.
    for name in &remaining {
        let name = SqlIdentifier::parse(name).expect("valid test database identifier");
        sqlx::query(AssertSqlSafe(format!(
            "DROP DATABASE IF EXISTS {} WITH (FORCE)",
            name.quoted()
        )))
        .execute(&mut conn)
        .await
        .expect("drop leftover test database");
    }
    conn.close().await.expect("close Postgres connection");
    underlay_testing::TestDbServer::from_url(url.expose())
        .expect("valid test database server URL")
        .clear_templates()
        .await
        .expect("clear test database templates");
    assert!(
        remaining.is_empty(),
        "test databases were left by the suite and removed: {remaining:?}"
    );
    println!("No test databases remain; cached templates cleared");
}

#[tokio::test]
#[ignore = "requires disposable Postgres; run effigy dev:test"]
async fn test_delete_user_cascade() {
    let db = setup_test_db().await;

    // Create user, project, and task
    let user = create_test_user(db.pool(), Default::default()).await;
    let project = create_test_project(db.pool(), user.id, Default::default()).await;
    let _task = create_test_task(db.pool(), project.id, Default::default()).await;

    // Delete user (should cascade)
    delete_user(db.pool(), user.id)
        .await
        .expect("delete should succeed");

    // Verify user is gone
    let row: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM auth.users WHERE id = $1")
        .bind(user.id)
        .fetch_optional(db.pool())
        .await
        .expect("query should succeed");
    assert!(row.is_none(), "user should be deleted");

    // Verify project is gone
    let row: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM acme.projects WHERE id = $1")
        .bind(project.id)
        .fetch_optional(db.pool())
        .await
        .expect("query should succeed");
    assert!(row.is_none(), "project should be deleted");
    db.cleanup().await;
}
