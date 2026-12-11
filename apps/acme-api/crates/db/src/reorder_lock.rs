//! Coordinate membership changes with Underlay scoped reorders.

use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use underlay_db::{lock_reorder_scope_in_tx, QualifiedTableName, ReorderScope};

pub(crate) async fn begin(pool: &PgPool) -> Result<Transaction<'_, Postgres>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED")
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

pub(crate) async fn lock_all(conn: &mut PgConnection, table: &str) -> Result<(), sqlx::Error> {
    let table = QualifiedTableName::parse(table).expect("static table name");
    lock_reorder_scope_in_tx(conn, &table, ReorderScope::none()).await
}
