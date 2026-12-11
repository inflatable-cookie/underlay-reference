use acme_db::{categories, tasks};
use acme_test_utils::setup_test_db;
use std::time::Duration;
use underlay_db::{reorder_scoped_in_tx, QualifiedTableName, ReorderScope, SqlIdentifier};
use uuid::Uuid;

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
    let tx = hold_category_reorder(pool).await;
    let writer_pool = pool.clone();
    let writer_slug = slug.clone();
    let mut writer = tokio::spawn(async move {
        categories::create_category(&writer_pool, id, "race", &writer_slug, None, None).await
    });
    assert!(
        tokio::time::timeout(Duration::from_millis(150), &mut writer)
            .await
            .is_err()
    );
    tx.commit().await.unwrap();
    writer.await.unwrap().unwrap();
    categories::soft_delete_category(pool, id, Uuid::new_v4())
        .await
        .unwrap();
    let tx = hold_category_reorder(pool).await;
    let writer_pool = pool.clone();
    let mut writer =
        tokio::spawn(async move { categories::restore_category(&writer_pool, id).await });
    assert!(
        tokio::time::timeout(Duration::from_millis(150), &mut writer)
            .await
            .is_err()
    );
    tx.commit().await.unwrap();
    assert!(writer.await.unwrap().unwrap().is_some());
    sqlx::query("DELETE FROM acme.categories WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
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
        let writer_pool = pool.clone();
        let task_id = task.id;
        let mut writer = tokio::spawn(async move {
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
        assert!(
            tokio::time::timeout(Duration::from_millis(150), &mut writer)
                .await
                .is_err()
        );
        reorder.commit().await.unwrap();
        writer.await.unwrap();
    }
    acme_test_utils::cleanup::delete_user(pool, user.id)
        .await
        .unwrap();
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
    let reorder_a = hold_task_reorder(pool, a.id).await;
    let reorder_b = hold_task_reorder(pool, b.id).await;
    let writer_pool = pool.clone();
    let mut writer = tokio::spawn(async move {
        tasks::batch_soft_delete_tasks(&writer_pool, &[task_a.id, task_b.id], Uuid::new_v4()).await
    });
    assert!(
        tokio::time::timeout(Duration::from_millis(150), &mut writer)
            .await
            .is_err()
    );
    // Releasing one scope is not enough: the batch still waits on the other.
    reorder_a.commit().await.unwrap();
    assert!(
        tokio::time::timeout(Duration::from_millis(150), &mut writer)
            .await
            .is_err()
    );
    reorder_b.commit().await.unwrap();
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(5), writer)
            .await
            .expect("batch writer stayed blocked after both reorders released")
            .unwrap()
            .unwrap(),
        2
    );
    acme_test_utils::cleanup::delete_user(pool, user.id)
        .await
        .unwrap();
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
    let reorder = hold_task_reorder(pool, a.id).await;
    // A writer in the untouched project is not blocked by the reorder.
    let writer_pool = pool.clone();
    let other = tokio::spawn(async move {
        tasks::create_task(
            &writer_pool,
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
    let row = tokio::time::timeout(Duration::from_secs(5), other)
        .await
        .expect("writer to a different project blocked on an unrelated reorder")
        .unwrap()
        .unwrap();
    assert_eq!(row.project_id, b.id);
    // A writer in the held project still waits for the reorder.
    let writer_pool = pool.clone();
    let mut same = tokio::spawn(async move {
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
    assert!(tokio::time::timeout(Duration::from_millis(150), &mut same)
        .await
        .is_err());
    reorder.commit().await.unwrap();
    let row = tokio::time::timeout(Duration::from_secs(5), same)
        .await
        .expect("writer stayed blocked after its reorder released")
        .unwrap()
        .unwrap();
    assert_eq!(row.project_id, a.id);
    acme_test_utils::cleanup::delete_user(pool, user.id)
        .await
        .unwrap();
}
