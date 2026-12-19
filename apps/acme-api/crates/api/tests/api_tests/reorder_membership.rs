use acme_db::{categories, tasks};
use acme_test_utils::setup_test_db;
use sqlx::{postgres::PgPoolOptions, PgConnection, PgPool};
use std::time::Duration;
use tokio::task::JoinHandle;
use underlay_db::{reorder_scoped_in_tx, QualifiedTableName, ReorderScope, SqlIdentifier};
use uuid::Uuid;

const LOCK_TIMEOUT: Duration = Duration::from_secs(5);

async fn connect_writer(pool: &PgPool) -> (PgPool, i32) {
    // Give the writer its own backend even when both fixture connections hold reorders.
    let writer = PgPoolOptions::new()
        .max_connections(1)
        .connect_with(pool.connect_options().as_ref().clone())
        .await
        .unwrap();
    let pid = sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(&writer)
        .await
        .unwrap();
    (writer, pid)
}

async fn wait_for_reorder_lock<T>(
    holder: &mut PgConnection,
    writer_pid: i32,
    writer: &JoinHandle<T>,
) {
    tokio::time::timeout(LOCK_TIMEOUT, async {
        loop {
            let waiting: bool = sqlx::query_scalar(
                "SELECT pg_backend_pid() = ANY(pg_blocking_pids($1))
                 AND EXISTS (
                     SELECT 1 FROM pg_locks
                     WHERE pid = $1 AND locktype = 'advisory' AND NOT granted
                 )",
            )
            .bind(writer_pid)
            .fetch_one(&mut *holder)
            .await
            .unwrap();
            if waiting {
                return;
            }
            assert!(
                !writer.is_finished(),
                "writer finished before waiting on the reorder"
            );
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("writer never waited on the reorder's advisory lock");
}

// Hold a real reorder open so the membership writer must wait for its lock.
async fn hold_category_reorder(pool: &sqlx::PgPool) -> sqlx::Transaction<'_, sqlx::Postgres> {
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED")
        .execute(&mut *tx)
        .await
        .unwrap();
    let ids: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM acme.categories WHERE deleted_at IS NULL ORDER BY id")
            .fetch_all(&mut *tx)
            .await
            .unwrap();
    let table = QualifiedTableName::parse("acme.categories").unwrap();
    let id = SqlIdentifier::parse("id").unwrap();
    let weight = SqlIdentifier::parse("weight").unwrap();
    let deleted = SqlIdentifier::parse("deleted_at").unwrap();
    reorder_scoped_in_tx(
        &mut tx,
        &table,
        &id,
        &weight,
        ReorderScope::none().exclude_deleted(&deleted),
        &ids,
    )
    .await
    .unwrap();
    tx
}

#[tokio::test]
#[ignore = "requires disposable Postgres; run effigy dev:test"]
async fn category_insert_and_restore_wait_for_reorder() {
    let db = setup_test_db().await;
    let pool = db.pool();
    let id = Uuid::new_v4();
    let slug = format!("test-reorder-{id}");
    let mut tx = hold_category_reorder(pool).await;
    let (writer_pool, writer_pid) = connect_writer(pool).await;
    let insert_pool = writer_pool.clone();
    let writer_slug = slug.clone();
    let writer = tokio::spawn(async move {
        categories::create_category(&insert_pool, id, "race", &writer_slug, None, None, None).await
    });
    wait_for_reorder_lock(&mut tx, writer_pid, &writer).await;
    tx.commit().await.unwrap();
    writer.await.unwrap().unwrap();
    categories::soft_delete_category(pool, id, Uuid::new_v4())
        .await
        .unwrap();
    let mut tx = hold_category_reorder(pool).await;
    let writer = tokio::spawn(async move { categories::restore_category(&writer_pool, id).await });
    wait_for_reorder_lock(&mut tx, writer_pid, &writer).await;
    tx.commit().await.unwrap();
    assert!(writer.await.unwrap().unwrap().is_some());
    sqlx::query("DELETE FROM acme.categories WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
    db.cleanup().await;
}

// The app has no move endpoint. This exercises the required protocol for a
// future move, against a reorder in each of its two project scopes.
#[tokio::test]
#[ignore = "requires disposable Postgres; run effigy dev:test"]
async fn moving_between_projects_waits_for_both_reorder_scopes() {
    use acme_test_utils::fixtures::{create_test_project, create_test_task, create_test_user};
    use underlay_db::lock_reorder_scope_in_tx;
    let db = setup_test_db().await;
    let pool = db.pool();
    let user = create_test_user(pool, Default::default()).await;
    let a = create_test_project(pool, user.id, Default::default()).await;
    let b = create_test_project(pool, user.id, Default::default()).await;
    let task = create_test_task(pool, a.id, Default::default()).await;
    let (writer_pool, writer_pid) = connect_writer(pool).await;
    for (source, destination) in [(a.id, b.id), (b.id, a.id)] {
        let mut reorder = pool.begin().await.unwrap();
        let table = QualifiedTableName::parse("acme.tasks").unwrap();
        let id = SqlIdentifier::parse("id").unwrap();
        let position = SqlIdentifier::parse("position").unwrap();
        let parent = SqlIdentifier::parse("project_id").unwrap();
        let deleted = SqlIdentifier::parse("deleted_at").unwrap();
        // Alternate which end of the move is blocked by a reorder.
        let blocked = if source == a.id { source } else { destination };
        let ids = if blocked == source {
            vec![task.id]
        } else {
            vec![]
        };
        reorder_scoped_in_tx(
            &mut reorder,
            &table,
            &id,
            &position,
            ReorderScope::parent(&parent, blocked).exclude_deleted(&deleted),
            &ids,
        )
        .await
        .unwrap();
        let writer_pool = writer_pool.clone();
        let task_id = task.id;
        let writer = tokio::spawn(async move {
            let mut tx = writer_pool.begin().await.unwrap();
            sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED")
                .execute(&mut *tx)
                .await
                .unwrap();
            let table = QualifiedTableName::parse("acme.tasks").unwrap();
            let parent = SqlIdentifier::parse("project_id").unwrap();
            let mut scopes = [source, destination];
            scopes.sort();
            for project in scopes {
                lock_reorder_scope_in_tx(&mut tx, &table, ReorderScope::parent(&parent, project))
                    .await
                    .unwrap();
            }
            sqlx::query("UPDATE acme.tasks SET project_id = $1 WHERE id = $2")
                .bind(destination)
                .bind(task_id)
                .execute(&mut *tx)
                .await
                .unwrap();
            tx.commit().await.unwrap();
        });
        wait_for_reorder_lock(&mut reorder, writer_pid, &writer).await;
        reorder.commit().await.unwrap();
        writer.await.unwrap();
    }
    acme_test_utils::cleanup::delete_user(pool, user.id)
        .await
        .unwrap();
    db.cleanup().await;
}

// Hold a scoped task reorder open for one project, so a membership writer
// touching that project must wait for its lock.
async fn hold_task_reorder(
    pool: &sqlx::PgPool,
    project_id: Uuid,
) -> sqlx::Transaction<'_, sqlx::Postgres> {
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED")
        .execute(&mut *tx)
        .await
        .unwrap();
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM acme.tasks WHERE project_id = $1 AND deleted_at IS NULL ORDER BY id",
    )
    .bind(project_id)
    .fetch_all(&mut *tx)
    .await
    .unwrap();
    let table = QualifiedTableName::parse("acme.tasks").unwrap();
    let id = SqlIdentifier::parse("id").unwrap();
    let position = SqlIdentifier::parse("position").unwrap();
    let parent = SqlIdentifier::parse("project_id").unwrap();
    let deleted = SqlIdentifier::parse("deleted_at").unwrap();
    reorder_scoped_in_tx(
        &mut tx,
        &table,
        &id,
        &position,
        ReorderScope::parent(&parent, project_id).exclude_deleted(&deleted),
        &ids,
    )
    .await
    .unwrap();
    tx
}

// A batch writer locks every parent it touches: with reorders held open in
// two projects it stays blocked until both release, then deletes both rows.
#[tokio::test]
#[ignore = "requires disposable Postgres; run effigy dev:test"]
async fn batch_soft_delete_waits_for_every_parent_scope() {
    use acme_test_utils::fixtures::{create_test_project, create_test_task, create_test_user};
    let db = setup_test_db().await;
    let pool = db.pool();
    let user = create_test_user(pool, Default::default()).await;
    let a = create_test_project(pool, user.id, Default::default()).await;
    let b = create_test_project(pool, user.id, Default::default()).await;
    let task_a = create_test_task(pool, a.id, Default::default()).await;
    let task_b = create_test_task(pool, b.id, Default::default()).await;
    // Release the scopes in the order the batch acquires them.
    let mut projects = [a.id, b.id];
    projects.sort_unstable();
    let mut first = hold_task_reorder(pool, projects[0]).await;
    let mut second = hold_task_reorder(pool, projects[1]).await;
    let (writer_pool, writer_pid) = connect_writer(pool).await;
    let writer = tokio::spawn(async move {
        tasks::batch_soft_delete_tasks(&writer_pool, &[task_a.id, task_b.id], Uuid::new_v4()).await
    });
    wait_for_reorder_lock(&mut first, writer_pid, &writer).await;
    first.commit().await.unwrap();
    wait_for_reorder_lock(&mut second, writer_pid, &writer).await;
    second.commit().await.unwrap();
    assert_eq!(
        tokio::time::timeout(LOCK_TIMEOUT, writer)
            .await
            .expect("batch writer stayed blocked after both reorders released")
            .unwrap()
            .unwrap(),
        2
    );
    acme_test_utils::cleanup::delete_user(pool, user.id)
        .await
        .unwrap();
    db.cleanup().await;
}

// Scoped locks stop serialising disjoint parents: while a reorder holds one
// project, a writer in another project proceeds but a writer in the held
// project still waits.
#[tokio::test]
#[ignore = "requires disposable Postgres; run effigy dev:test"]
async fn writers_to_different_projects_do_not_block_each_other() {
    use acme_test_utils::fixtures::{create_test_project, create_test_user};
    let db = setup_test_db().await;
    let pool = db.pool();
    let user = create_test_user(pool, Default::default()).await;
    let a = create_test_project(pool, user.id, Default::default()).await;
    let b = create_test_project(pool, user.id, Default::default()).await;
    let mut reorder = hold_task_reorder(pool, a.id).await;
    let (writer_pool, writer_pid) = connect_writer(pool).await;
    // A writer in the untouched project is not blocked by the reorder.
    let other_pool = writer_pool.clone();
    let other = tokio::spawn(async move {
        tasks::create_task(
            &other_pool,
            Uuid::new_v4(),
            b.id,
            "other",
            None,
            None,
            "medium",
            None,
        )
        .await
    });
    let row = tokio::time::timeout(LOCK_TIMEOUT, other)
        .await
        .expect("writer to a different project blocked on an unrelated reorder")
        .unwrap()
        .unwrap();
    assert_eq!(row.project_id, b.id);
    // A writer in the held project still waits for the reorder.
    let same = tokio::spawn(async move {
        tasks::create_task(
            &writer_pool,
            Uuid::new_v4(),
            a.id,
            "same",
            None,
            None,
            "medium",
            None,
        )
        .await
    });
    wait_for_reorder_lock(&mut reorder, writer_pid, &same).await;
    reorder.commit().await.unwrap();
    let row = tokio::time::timeout(LOCK_TIMEOUT, same)
        .await
        .expect("writer stayed blocked after its reorder released")
        .unwrap()
        .unwrap();
    assert_eq!(row.project_id, a.id);
    acme_test_utils::cleanup::delete_user(pool, user.id)
        .await
        .unwrap();
    db.cleanup().await;
}
