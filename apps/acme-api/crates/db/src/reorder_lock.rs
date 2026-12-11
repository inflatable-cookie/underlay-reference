//! Coordinate membership changes with Underlay scoped reorders.

use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use underlay_db::{
    lock_reorder_scope_in_tx, lock_reorder_scopes_in_tx, QualifiedTableName, ReorderScope,
};
use uuid::Uuid;

pub(crate) async fn begin(pool: &PgPool) -> Result<Transaction<'_, Postgres>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED")
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

/// Take the whole-table reorder lock.
///
/// Only for the global-scope tables (`acme.projects`, `acme.categories`),
/// whose reorders run with `ReorderScope::none()` and therefore have no
/// parent scope to lock, and for writes whose parent set genuinely cannot be
/// known up front. Task writes that know their parent project(s) use
/// `lock_task_scope` / `lock_task_scopes` below so writes to different
/// projects stop serialising.
pub(crate) async fn lock_all(conn: &mut PgConnection, table: &str) -> Result<(), sqlx::Error> {
    let table = QualifiedTableName::parse(table).expect("static table name");
    lock_reorder_scope_in_tx(conn, &table, ReorderScope::none()).await
}

fn tasks_table() -> QualifiedTableName {
    QualifiedTableName::parse("acme.tasks").expect("static table name")
}

fn task_parent_column() -> underlay_db::SqlIdentifier {
    underlay_db::SqlIdentifier::parse("project_id").expect("static column name")
}

/// Lock the reorder scope of the single project a task write touches.
///
/// The soft-delete filter shares the same lock as the unfiltered scope, so a
/// plain parent scope coordinates with both active-only and all-row reorders.
pub(crate) async fn lock_task_scope(
    conn: &mut PgConnection,
    project_id: Uuid,
) -> Result<(), sqlx::Error> {
    lock_reorder_scope_in_tx(
        conn,
        &tasks_table(),
        ReorderScope::parent(&task_parent_column(), project_id),
    )
    .await
}

/// Lock every project scope a batch or cascade task write touches.
///
/// Parents are locked in sorted UUID order inside
/// `lock_reorder_scopes_in_tx`, so overlapping batches acquire them in the
/// same order and cannot deadlock against each other.
pub(crate) async fn lock_task_scopes(
    conn: &mut PgConnection,
    project_ids: &[Uuid],
) -> Result<(), sqlx::Error> {
    lock_reorder_scopes_in_tx(conn, &tasks_table(), &task_parent_column(), project_ids).await
}
