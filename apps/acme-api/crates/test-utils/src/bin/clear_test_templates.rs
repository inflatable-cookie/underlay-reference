//! Verify test databases were removed and clear the external server's templates.
use sqlx::postgres::PgConnectOptions;
use sqlx::{AssertSqlSafe, Connection, PgConnection};
use underlay_db::SqlIdentifier;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let postgres = &acme_test_utils::test_config().shared.services.postgres;
    let url = postgres
        .test_url
        .as_ref()
        .or(postgres.url.as_ref())
        .expect("test database URL required");
    let options: PgConnectOptions = url.expose().parse()?;
    let mut conn = PgConnection::connect_with(&options.database("postgres")).await?;
    let remaining: Vec<String> = sqlx::query_scalar(
        "SELECT datname::text FROM pg_database WHERE datname ~ '^underlay_test_[0-9a-f]{32}$' AND pg_get_userbyid(datdba) = current_user ORDER BY datname"
    ).fetch_all(&mut conn).await?;
    // A panicking test cannot call async cleanup. Remove its databases from
    // the disposable profile, but still fail the suite so the leak is visible.
    for name in &remaining {
        let name = SqlIdentifier::parse(name)?;
        sqlx::query(AssertSqlSafe(format!(
            "DROP DATABASE IF EXISTS {} WITH (FORCE)",
            name.quoted()
        )))
        .execute(&mut conn)
        .await?;
    }
    conn.close().await?;
    underlay_testing::TestDbServer::from_url(url.expose())?
        .clear_templates()
        .await?;
    if !remaining.is_empty() {
        return Err(
            format!("test databases were left by the suite and removed: {remaining:?}").into(),
        );
    }
    println!("No test databases remain; cached templates cleared");
    Ok(())
}
