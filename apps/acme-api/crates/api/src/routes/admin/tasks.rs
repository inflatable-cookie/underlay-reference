//! Task admin routes.
//!
//! Demonstrates:
//! - Nested resource routes (projects/:id/tasks)
//! - Filtering by status, priority
//! - Reordering within parent
//! - Label management (many-to-many relations)

use axum::{
    extract::{Path, Query, State},
    http::HeaderMap,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use chrono::NaiveDate;
use nightfire::NightfireValue;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use underlay_http::{context::RequestContext, query::QueryParams, ApiError};
use underlay_storage::media::MediaUsageProvenanceKind;
use uuid::Uuid as RawUuid;

use acme_core::Uuid;
use acme_db::{activity, media, tasks};

use crate::nightfire::{
    notes::build_notes_media_registry, prepare_nightfire_value, sync_nightfire_block_media_usage,
    PreparedNightfireValue,
};
use crate::routes::admin::freshness::{
    build_etag_cache_headers, detail_etag, if_match_mismatch, maybe_not_modified,
    precondition_failed_error,
};
use crate::routes::admin::reorder_conflict::reorder_conflict_error;
use crate::state::{AdminUser, AppState};

// ============================================================================
// DTOs
// ============================================================================

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct TaskResponse {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub description: Option<String>,
    pub notes: Option<Value>,
    pub status: String,
    pub priority: String,
    pub due_date: Option<String>,
    pub completed_at: Option<String>,
    pub position: i32,
    pub weight: i32,
    pub created_at: String,
    pub updated_at: String,
}

impl From<tasks::TaskRow> for TaskResponse {
    fn from(row: tasks::TaskRow) -> Self {
        Self {
            id: row.id.to_string(),
            project_id: row.project_id.to_string(),
            title: row.title,
            description: row.description,
            notes: row.notes,
            status: row.status,
            priority: row.priority,
            due_date: row.due_date.map(|d| d.to_string()),
            completed_at: row.completed_at.map(|dt| dt.to_rfc3339()),
            position: row.position,
            weight: row.weight,
            created_at: row.created_at.to_rfc3339(),
            updated_at: row.updated_at.to_rfc3339(),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct TaskWithLabelsResponse {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub description: Option<String>,
    pub notes: Option<Value>,
    pub status: String,
    pub priority: String,
    pub due_date: Option<String>,
    pub completed_at: Option<String>,
    pub position: i32,
    pub weight: i32,
    pub created_at: String,
    pub updated_at: String,
    pub label_count: i64,
}

impl From<tasks::TaskWithLabelsRow> for TaskWithLabelsResponse {
    fn from(row: tasks::TaskWithLabelsRow) -> Self {
        Self {
            id: row.id.to_string(),
            project_id: row.project_id.to_string(),
            title: row.title,
            description: row.description,
            notes: row.notes,
            status: row.status,
            priority: row.priority,
            due_date: row.due_date.map(|d| d.to_string()),
            completed_at: row.completed_at.map(|dt| dt.to_rfc3339()),
            position: row.position,
            weight: row.weight,
            created_at: row.created_at.to_rfc3339(),
            updated_at: row.updated_at.to_rfc3339(),
            label_count: row.label_count,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct LabelResponse {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub color: String,
    pub weight: i32,
    pub created_at: String,
    pub updated_at: String,
}

impl From<tasks::LabelRow> for LabelResponse {
    fn from(row: tasks::LabelRow) -> Self {
        Self {
            id: row.id.to_string(),
            project_id: row.project_id.to_string(),
            name: row.name,
            color: row.color,
            weight: row.weight,
            created_at: row.created_at.to_rfc3339(),
            updated_at: row.updated_at.to_rfc3339(),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct CreateTaskRequest {
    pub title: String,
    pub description: Option<String>,
    pub notes: Option<NightfireValue>,
    pub priority: Option<String>,
    pub due_date: Option<NaiveDate>,
    pub label_ids: Option<Vec<Uuid>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct ListTasksQuery {
    #[serde(flatten)]
    pub query: QueryParams,
    pub variant: Option<String>,
    pub page: Option<u32>,
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct UpdateTaskRequest {
    pub title: Option<String>,
    pub description: Option<Option<String>>,
    pub notes: Option<Option<NightfireValue>>,
    pub status: Option<String>,
    pub priority: Option<String>,
    pub due_date: Option<Option<NaiveDate>>,
    pub label_ids: Option<Vec<Uuid>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct CreateLabelRequest {
    pub name: String,
    pub color: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct UpdateLabelRequest {
    pub name: Option<String>,
    pub color: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct ListLabelsQuery {
    #[serde(flatten)]
    pub query: QueryParams,
    pub page: Option<u32>,
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct ReorderRequest {
    pub ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct SetLabelsRequest {
    pub label_ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct BatchDeleteTasksRequest {
    pub ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct BatchUpdateTaskStatusRequest {
    pub ids: Vec<Uuid>,
    pub status: String,
}

// ============================================================================
// Task Handlers
// ============================================================================

// ApiError is the canonical error type here; boxing it would force
// map_err at every `?` call site (matches underlay-http house style).
#[allow(clippy::result_large_err)]
fn prepare_task_notes(
    notes: Option<NightfireValue>,
) -> Result<Option<PreparedNightfireValue>, ApiError> {
    prepare_nightfire_value(
        notes,
        "tasks.notes.serialize",
        "tasks.notes_serialize_failed",
        "Failed to serialize task notes",
    )
}

async fn sync_task_notes_media_usage(
    pool: &acme_db::DbPool,
    task_id: RawUuid,
    notes: Option<&NightfireValue>,
) -> Result<(), ApiError> {
    let repo = media::AcmeMediaUsageSyncRepo::new(pool);
    sync_nightfire_block_media_usage(
        &repo,
        "task",
        task_id,
        "notes",
        notes,
        MediaUsageProvenanceKind::ContentSync,
        build_notes_media_registry(),
        "tasks.notes_media_sync_failed",
        "Failed to sync task note media usage",
        "tasks.notes_media_sync_failed",
        "Failed to sync task note media usage",
    )
    .await
}

/// List tasks for a project (admin).
///
/// Supports filtering and sorting:
/// - `sort=position:asc,dueDate:asc`
/// - `filter[status]=pending`
/// - `filter[priority]=high`
pub async fn list_tasks(
    AdminUser(_user): AdminUser,
    State(state): State<AppState>,
    axum::extract::RawQuery(raw_query): axum::extract::RawQuery,
    Path(project_id): Path<Uuid>,
    Query(params): Query<ListTasksQuery>,
) -> Result<Response, ApiError> {
    QueryParams::from_query_string_strict(raw_query.as_deref().unwrap_or_default())?;
    let pool = state.local_auth.pool();
    let project_id = project_id.into_inner();
    let page = params.page.unwrap_or(1).max(1);
    let limit = params.limit.unwrap_or(20).clamp(1, 100);
    let offset = (page.saturating_sub(1) * limit) as i64;

    let variant = match params.variant.as_deref().unwrap_or("open") {
        "open" => Some("open"),
        "completed" => Some("completed"),
        "all" => Some("all"),
        other => {
            return Err(ApiError::bad_request(
                "tasks.invalid_variant",
                "Invalid task list variant supplied",
            )
            .with_context(serde_json::json!({
                "operation": "tasks.list",
                "project_id": project_id,
                "variant": other,
                "allowed_variants": ["open", "completed", "all"]
            })));
        }
    };

    match tasks::list_tasks_admin(
        pool,
        project_id,
        &params.query,
        variant,
        limit as i64,
        offset,
    )
    .await
    {
        Ok(task_list) => {
            let response: Vec<TaskWithLabelsResponse> =
                task_list.data.into_iter().map(Into::into).collect();
            Ok(Json(underlay_http::PageList {
                data: response,
                total: task_list.total as u64,
                has_more: task_list.has_more,
            })
            .into_response())
        }
        Err(e) => {
            tracing::error!("Failed to list tasks: {}", e);
            Err(crate::db_errors::internal_with_diagnostics(
                "tasks.list_failed",
                "Failed to list tasks",
                &e,
            )
            .with_context(serde_json::json!({
                "operation": "tasks.list",
                "project_id": project_id
            })))
        }
    }
}

/// Get a single task.
pub async fn get_task(
    AdminUser(_user): AdminUser,
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((_project_id, task_id)): Path<(Uuid, Uuid)>,
) -> Result<Response, ApiError> {
    let pool = state.local_auth.pool();
    let task_id = task_id.into_inner();

    match tasks::get_task(pool, task_id).await {
        Ok(Some(task)) => {
            let etag = detail_etag("task", &task.id.to_string(), &task.updated_at.to_rfc3339());
            if let Some(not_modified) = maybe_not_modified(&headers, &etag) {
                return Ok(not_modified);
            }
            let response: TaskResponse = task.into();
            let response_headers = build_etag_cache_headers(&etag);
            Ok((
                response_headers,
                Json(serde_json::json!({ "data": response })),
            )
                .into_response())
        }
        Ok(None) => Err(
            ApiError::not_found("tasks.not_found", "Task not found").with_context(
                serde_json::json!({
                    "operation": "tasks.get",
                    "task_id": task_id
                }),
            ),
        ),
        Err(e) => {
            tracing::error!("Failed to get task: {}", e);
            Err(crate::db_errors::internal_with_diagnostics(
                "tasks.get_failed",
                "Failed to get task",
                &e,
            )
            .with_context(serde_json::json!({
                "operation": "tasks.get",
                "task_id": task_id
            })))
        }
    }
}

/// Create a task (admin).
pub async fn create_task(
    AdminUser(user): AdminUser,
    State(state): State<AppState>,
    ctx: RequestContext,
    Path(project_id): Path<Uuid>,
    Json(req): Json<CreateTaskRequest>,
) -> Result<Response, ApiError> {
    let pool = state.local_auth.pool();
    let task_id = Uuid::new_v7().into_inner();
    let project_id = project_id.into_inner();
    let CreateTaskRequest {
        title,
        description,
        notes: request_notes,
        priority,
        due_date,
        label_ids,
    } = req;
    let priority = priority.as_deref().unwrap_or("medium");
    let notes = prepare_task_notes(request_notes)?;

    // Create the task
    match tasks::create_task(
        pool,
        task_id,
        project_id,
        &title,
        description.as_deref(),
        notes.as_ref().map(|value| value.json()),
        priority,
        due_date,
    )
    .await
    {
        Ok(task) => {
            // Set labels if provided
            if let Some(label_ids) = label_ids {
                let ids: Vec<_> = label_ids.iter().map(|id| id.into_inner()).collect();
                if let Err(e) = tasks::set_task_labels(pool, task_id, &ids).await {
                    tracing::warn!("Failed to set task labels: {}", e);
                }
            }

            sync_task_notes_media_usage(pool, task_id, notes.as_ref().map(|value| value.value()))
                .await?;

            // Log activity
            activity::log_activity_reported(
                pool,
                activity::LogActivityParams {
                    user_id: Some(user.user_id.0.into_inner()),
                    action: "create",
                    resource_type: "task",
                    resource_id: task_id,
                    details: Some(
                        serde_json::json!({ "title": title, "project_id": project_id.to_string() }),
                    ),
                    correlation_id: Some(ctx.request_id()),
                    ip_address: None,
                },
            )
            .await;

            let response: TaskResponse = task.into();
            Ok((
                StatusCode::CREATED,
                Json(serde_json::json!({ "data": response })),
            )
                .into_response())
        }
        Err(e) => {
            tracing::error!("Failed to create task: {}", e);
            Err(crate::db_errors::internal_with_diagnostics(
                "tasks.create_failed",
                "Failed to create task",
                &e,
            )
            .with_context(serde_json::json!({
                "operation": "tasks.create",
                "task_id": task_id,
                "project_id": project_id,
                "title": &title
            })))
        }
    }
}

/// Update a task (admin).
pub async fn update_task(
    AdminUser(user): AdminUser,
    State(state): State<AppState>,
    headers: HeaderMap,
    ctx: RequestContext,
    Path((project_id, task_id)): Path<(Uuid, Uuid)>,
    Json(req): Json<UpdateTaskRequest>,
) -> Result<Response, ApiError> {
    let pool = state.local_auth.pool();
    let project_id = project_id.into_inner();
    let task_id_inner = task_id.into_inner();
    let UpdateTaskRequest {
        title,
        description,
        notes: request_notes,
        status,
        priority,
        due_date,
        label_ids,
    } = req;
    let notes = prepare_task_notes(request_notes.clone().flatten())?;

    let current = match tasks::get_task(pool, task_id_inner).await {
        Ok(Some(task)) => task,
        Ok(None) => {
            return Err(
                ApiError::not_found("tasks.not_found", "Task not found").with_context(
                    serde_json::json!({
                        "operation": "tasks.update",
                        "task_id": task_id_inner
                    }),
                ),
            );
        }
        Err(e) => {
            tracing::error!("Failed to load current task before update: {}", e);
            return Err(crate::db_errors::internal_with_diagnostics(
                "tasks.update_failed",
                "Failed to update task",
                &e,
            )
            .with_context(serde_json::json!({
                "operation": "tasks.update",
                "task_id": task_id_inner
            })));
        }
    };

    let current_etag = detail_etag(
        "task",
        &current.id.to_string(),
        &current.updated_at.to_rfc3339(),
    );
    if if_match_mismatch(&headers, &current_etag) {
        return Err(precondition_failed_error().with_context(serde_json::json!({
            "operation": "tasks.update",
            "task_id": task_id_inner
        })));
    }

    match tasks::update_task(
        pool,
        task_id_inner,
        project_id,
        title.as_deref(),
        description.as_ref().map(|d| d.as_deref()),
        request_notes
            .as_ref()
            .map(|_| notes.as_ref().map(|value| value.json())),
        status.as_deref(),
        priority.as_deref(),
        due_date,
    )
    .await
    {
        Ok(Some(task)) => {
            // Update labels if provided
            if let Some(label_ids) = label_ids {
                let ids: Vec<_> = label_ids.iter().map(|id| id.into_inner()).collect();
                if let Err(e) = tasks::set_task_labels(pool, task_id_inner, &ids).await {
                    tracing::warn!("Failed to update task labels: {}", e);
                }
            }

            if request_notes.is_some() {
                sync_task_notes_media_usage(
                    pool,
                    task_id_inner,
                    notes.as_ref().map(|value| value.value()),
                )
                .await?;
            }

            // Log activity
            activity::log_activity_reported(
                pool,
                activity::LogActivityParams {
                    user_id: Some(user.user_id.0.into_inner()),
                    action: "update",
                    resource_type: "task",
                    resource_id: task_id_inner,
                    details: Some(serde_json::json!({ "title": task.title })),
                    correlation_id: Some(ctx.request_id()),
                    ip_address: None,
                },
            )
            .await;

            let response: TaskResponse = task.into();
            let etag = detail_etag("task", &response.id, &response.updated_at);
            let response_headers = build_etag_cache_headers(&etag);
            Ok((
                response_headers,
                Json(serde_json::json!({ "data": response })),
            )
                .into_response())
        }
        Ok(None) => Err(
            ApiError::not_found("tasks.not_found", "Task not found").with_context(
                serde_json::json!({
                    "operation": "tasks.update",
                    "task_id": task_id_inner
                }),
            ),
        ),
        Err(e) => {
            tracing::error!("Failed to update task: {}", e);
            Err(crate::db_errors::internal_with_diagnostics(
                "tasks.update_failed",
                "Failed to update task",
                &e,
            )
            .with_context(serde_json::json!({
                "operation": "tasks.update",
                "task_id": task_id_inner
            })))
        }
    }
}

/// Soft delete a task (admin).
pub async fn soft_delete_task(
    AdminUser(user): AdminUser,
    State(state): State<AppState>,
    ctx: RequestContext,
    Path((_project_id, task_id)): Path<(Uuid, Uuid)>,
) -> Result<Response, ApiError> {
    let pool = state.local_auth.pool();
    let batch_id = Uuid::new_v7().into_inner();
    let tid = task_id.into_inner();

    match tasks::soft_delete_task(pool, tid, batch_id).await {
        Ok(true) => {
            sync_task_notes_media_usage(pool, tid, None).await?;

            // Log activity
            activity::log_activity_reported(
                pool,
                activity::LogActivityParams {
                    user_id: Some(user.user_id.0.into_inner()),
                    action: "delete",
                    resource_type: "task",
                    resource_id: tid,
                    details: None,
                    correlation_id: Some(ctx.request_id()),
                    ip_address: None,
                },
            )
            .await;

            Ok(StatusCode::NO_CONTENT.into_response())
        }
        Ok(false) => Err(
            ApiError::not_found("tasks.not_found", "Task not found").with_context(
                serde_json::json!({
                    "operation": "tasks.soft_delete",
                    "task_id": tid
                }),
            ),
        ),
        Err(e) => {
            tracing::error!("Failed to soft delete task: {}", e);
            Err(crate::db_errors::internal_with_diagnostics(
                "tasks.soft_delete_failed",
                "Failed to delete task",
                &e,
            )
            .with_context(serde_json::json!({
                "operation": "tasks.soft_delete",
                "task_id": tid,
                "batch_id": batch_id
            })))
        }
    }
}

/// Reorder tasks within a project.
pub async fn reorder_tasks(
    AdminUser(_user): AdminUser,
    State(state): State<AppState>,
    Path(project_id): Path<Uuid>,
    Json(req): Json<ReorderRequest>,
) -> Result<Response, ApiError> {
    let pool = state.local_auth.pool();
    let project_id = project_id.into_inner();
    let ids: Vec<_> = req.ids.iter().map(|id| id.into_inner()).collect();

    match tasks::reorder_tasks(pool, project_id, &ids).await {
        Ok(result) => map_reorder_tasks_result(project_id, ids.len(), result),
        Err(e) => {
            tracing::error!("Failed to reorder tasks: {}", e);
            Err(crate::db_errors::internal_with_diagnostics(
                "tasks.reorder_failed",
                "Failed to reorder tasks",
                &e,
            )
            .with_context(serde_json::json!({
                "operation": "tasks.reorder",
                "project_id": project_id,
                "count": ids.len()
            })))
        }
    }
}

// ApiError is the canonical error type here; boxing it would force
// map_err at every `?` call site (matches underlay-http house style).
#[allow(clippy::result_large_err)]
fn map_reorder_tasks_result(
    project_id: RawUuid,
    submitted_count: usize,
    result: tasks::ReorderTasksResult,
) -> Result<Response, ApiError> {
    if !result.missing_from_submission.is_empty() || !result.not_found.is_empty() {
        let added_ids: Vec<String> = result
            .missing_from_submission
            .iter()
            .map(ToString::to_string)
            .collect();
        let removed_ids: Vec<String> = result.not_found.iter().map(ToString::to_string).collect();

        return Err(reorder_conflict_error(
            "tasks.reorder_conflict",
            "tasks.reorder",
            submitted_count,
            added_ids,
            removed_ids,
            serde_json::json!({ "project_id": project_id }),
        ));
    }

    Ok(
        Json(serde_json::json!({ "ok": true, "reordered_count": result.reordered_count }))
            .into_response(),
    )
}

#[cfg(test)]
#[path = "../../tests/routes/admin/tasks_tests.rs"]
mod tests;

// ============================================================================
// Label Handlers
// ============================================================================

/// List labels for a project (admin).
///
/// Supports filtering and sorting via query parameters:
/// - `sort=weight:asc,name:asc`
/// - `filter[name][like]=%search%`
pub async fn list_labels(
    AdminUser(_user): AdminUser,
    State(state): State<AppState>,
    axum::extract::RawQuery(raw_query): axum::extract::RawQuery,
    Path(project_id): Path<Uuid>,
    Query(params): Query<ListLabelsQuery>,
) -> Result<Response, ApiError> {
    QueryParams::from_query_string_strict(raw_query.as_deref().unwrap_or_default())?;
    let pool = state.local_auth.pool();
    let project_id = project_id.into_inner();
    let page = params.page.unwrap_or(1).max(1);
    let limit = params.limit.unwrap_or(20).clamp(1, 100);
    let offset = (page.saturating_sub(1) * limit) as i64;

    match tasks::list_labels_admin(pool, project_id, &params.query, limit as i64, offset).await {
        Ok(label_list) => {
            let response: Vec<LabelResponse> =
                label_list.data.into_iter().map(Into::into).collect();
            Ok(Json(underlay_http::PageList {
                data: response,
                total: label_list.total as u64,
                has_more: label_list.has_more,
            })
            .into_response())
        }
        Err(e) => {
            tracing::error!("Failed to list labels: {}", e);
            Err(crate::db_errors::internal_with_diagnostics(
                "labels.list_failed",
                "Failed to list labels",
                &e,
            )
            .with_context(serde_json::json!({
                "operation": "labels.list",
                "project_id": project_id
            })))
        }
    }
}

/// Get a single label.
pub async fn get_label(
    AdminUser(_user): AdminUser,
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((_project_id, label_id)): Path<(Uuid, Uuid)>,
) -> Result<Response, ApiError> {
    let pool = state.local_auth.pool();
    let label_id = label_id.into_inner();

    match tasks::get_label(pool, label_id).await {
        Ok(Some(label)) => {
            let etag = detail_etag(
                "label",
                &label.id.to_string(),
                &label.updated_at.to_rfc3339(),
            );
            if let Some(not_modified) = maybe_not_modified(&headers, &etag) {
                return Ok(not_modified);
            }
            let response: LabelResponse = label.into();
            let response_headers = build_etag_cache_headers(&etag);
            Ok((
                response_headers,
                Json(serde_json::json!({ "data": response })),
            )
                .into_response())
        }
        Ok(None) => Err(
            ApiError::not_found("labels.not_found", "Label not found").with_context(
                serde_json::json!({
                    "operation": "labels.get",
                    "label_id": label_id
                }),
            ),
        ),
        Err(e) => {
            tracing::error!("Failed to get label: {}", e);
            Err(crate::db_errors::internal_with_diagnostics(
                "labels.get_failed",
                "Failed to get label",
                &e,
            )
            .with_context(serde_json::json!({
                "operation": "labels.get",
                "label_id": label_id
            })))
        }
    }
}

/// Update a label.
pub async fn update_label(
    AdminUser(_user): AdminUser,
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((project_id, label_id)): Path<(Uuid, Uuid)>,
    Json(req): Json<UpdateLabelRequest>,
) -> Result<Response, ApiError> {
    let pool = state.local_auth.pool();
    let project_id = project_id.into_inner();
    let lid = label_id.into_inner();

    let current =
        match tasks::get_label(pool, lid).await {
            Ok(Some(label)) => label,
            Ok(None) => {
                return Err(ApiError::not_found("labels.not_found", "Label not found")
                    .with_context(serde_json::json!({
                        "operation": "labels.update",
                        "label_id": lid
                    })));
            }
            Err(e) => {
                tracing::error!("Failed to load current label before update: {}", e);
                return Err(crate::db_errors::internal_with_diagnostics(
                    "labels.update_failed",
                    "Failed to update label",
                    &e,
                )
                .with_context(serde_json::json!({
                    "operation": "labels.update",
                    "label_id": lid
                })));
            }
        };

    let current_etag = detail_etag(
        "label",
        &current.id.to_string(),
        &current.updated_at.to_rfc3339(),
    );
    if if_match_mismatch(&headers, &current_etag) {
        return Err(precondition_failed_error().with_context(serde_json::json!({
            "operation": "labels.update",
            "label_id": lid
        })));
    }

    match tasks::update_label(
        pool,
        lid,
        project_id,
        req.name.as_deref(),
        req.color.as_deref(),
    )
    .await
    {
        Ok(Some(label)) => {
            let response: LabelResponse = label.into();
            let etag = detail_etag("label", &response.id, &response.updated_at);
            let response_headers = build_etag_cache_headers(&etag);
            Ok((
                response_headers,
                Json(serde_json::json!({ "data": response })),
            )
                .into_response())
        }
        Ok(None) => Err(
            ApiError::not_found("labels.not_found", "Label not found").with_context(
                serde_json::json!({
                    "operation": "labels.update",
                    "label_id": lid
                }),
            ),
        ),
        Err(e) => {
            tracing::error!("Failed to update label: {}", e);

            // Check for unique constraint violation
            if let Some(db_err) = e.as_database_error() {
                if db_err.code().as_deref() == Some("23505") {
                    return Err(ApiError::conflict(
                        "label.name_exists",
                        "A label with this name already exists in this project",
                    )
                    .with_context(serde_json::json!({
                        "operation": "labels.update",
                        "project_id": project_id,
                        "label_id": lid
                    })));
                }
            }

            Err(crate::db_errors::internal_with_diagnostics(
                "labels.update_failed",
                "Failed to update label",
                &e,
            )
            .with_context(serde_json::json!({
                "operation": "labels.update",
                "project_id": project_id,
                "label_id": lid
            })))
        }
    }
}

/// Soft delete a label.
pub async fn soft_delete_label(
    AdminUser(_user): AdminUser,
    State(state): State<AppState>,
    Path((_project_id, label_id)): Path<(Uuid, Uuid)>,
) -> Result<Response, ApiError> {
    let pool = state.local_auth.pool();
    let batch_id = Uuid::new_v7().into_inner();
    let lid = label_id.into_inner();

    match tasks::soft_delete_label(pool, lid, batch_id).await {
        Ok(true) => Ok(StatusCode::NO_CONTENT.into_response()),
        Ok(false) => Err(
            ApiError::not_found("labels.not_found", "Label not found").with_context(
                serde_json::json!({
                    "operation": "labels.soft_delete",
                    "label_id": lid
                }),
            ),
        ),
        Err(e) => {
            tracing::error!("Failed to soft delete label: {}", e);
            Err(crate::db_errors::internal_with_diagnostics(
                "labels.soft_delete_failed",
                "Failed to delete label",
                &e,
            )
            .with_context(serde_json::json!({
                "operation": "labels.soft_delete",
                "label_id": lid,
                "batch_id": batch_id
            })))
        }
    }
}

/// Create a label for a project.
pub async fn create_label(
    AdminUser(_user): AdminUser,
    State(state): State<AppState>,
    Path(project_id): Path<Uuid>,
    Json(req): Json<CreateLabelRequest>,
) -> Result<Response, ApiError> {
    let pool = state.local_auth.pool();
    let label_id = Uuid::new_v7().into_inner();
    let color = req.color.as_deref().unwrap_or("#6366f1");
    let project_id = project_id.into_inner();

    match tasks::create_label(pool, label_id, project_id, &req.name, color).await {
        Ok(label) => {
            let response: LabelResponse = label.into();
            Ok((
                StatusCode::CREATED,
                Json(serde_json::json!({ "data": response })),
            )
                .into_response())
        }
        Err(e) => {
            tracing::error!("Failed to create label: {}", e);

            // Check for unique constraint violation
            if let Some(db_err) = e.as_database_error() {
                if db_err.code().as_deref() == Some("23505") {
                    return Err(ApiError::conflict(
                        "label.name_exists",
                        "A label with this name already exists in this project",
                    )
                    .with_context(serde_json::json!({
                        "operation": "labels.create",
                        "project_id": project_id,
                        "name": &req.name
                    })));
                }
            }

            Err(crate::db_errors::internal_with_diagnostics(
                "labels.create_failed",
                "Failed to create label",
                &e,
            )
            .with_context(serde_json::json!({
                "operation": "labels.create",
                "project_id": project_id,
                "name": &req.name
            })))
        }
    }
}

/// Get labels for a task.
pub async fn get_task_labels(
    AdminUser(_user): AdminUser,
    State(state): State<AppState>,
    Path((_project_id, task_id)): Path<(Uuid, Uuid)>,
) -> Result<Response, ApiError> {
    let pool = state.local_auth.pool();
    let task_id = task_id.into_inner();

    match tasks::get_labels_for_task(pool, task_id).await {
        Ok(labels) => {
            let response: Vec<LabelResponse> = labels.into_iter().map(Into::into).collect();
            Ok(Json(serde_json::json!({ "data": response })).into_response())
        }
        Err(e) => {
            tracing::error!("Failed to get task labels: {}", e);
            Err(crate::db_errors::internal_with_diagnostics(
                "labels.get_for_task_failed",
                "Failed to get task labels",
                &e,
            )
            .with_context(serde_json::json!({
                "operation": "labels.get_for_task",
                "task_id": task_id
            })))
        }
    }
}

/// Set labels for a task (replaces all).
pub async fn set_task_labels(
    AdminUser(_user): AdminUser,
    State(state): State<AppState>,
    Path((_project_id, task_id)): Path<(Uuid, Uuid)>,
    Json(req): Json<SetLabelsRequest>,
) -> Result<Response, ApiError> {
    let pool = state.local_auth.pool();
    let task_id = task_id.into_inner();
    let ids: Vec<_> = req.label_ids.iter().map(|id| id.into_inner()).collect();

    match tasks::set_task_labels(pool, task_id, &ids).await {
        Ok(()) => {
            // Return the updated labels
            match tasks::get_labels_for_task(pool, task_id).await {
                Ok(labels) => {
                    let response: Vec<LabelResponse> = labels.into_iter().map(Into::into).collect();
                    Ok(Json(serde_json::json!({ "data": response })).into_response())
                }
                Err(e) => {
                    tracing::error!("Failed to get updated labels: {}", e);
                    Ok(Json(serde_json::json!({ "ok": true })).into_response())
                }
            }
        }
        Err(e) => {
            tracing::error!("Failed to set task labels: {}", e);
            Err(crate::db_errors::internal_with_diagnostics(
                "labels.set_for_task_failed",
                "Failed to set task labels",
                &e,
            )
            .with_context(serde_json::json!({
                "operation": "labels.set_for_task",
                "task_id": task_id,
                "count": ids.len()
            })))
        }
    }
}

// ============================================================================
// Batch Operations
// ============================================================================

/// Batch delete tasks.
///
/// POST /v1/admin/projects/:project_id/tasks:batch-delete
pub async fn batch_delete_tasks(
    AdminUser(user): AdminUser,
    State(state): State<AppState>,
    ctx: RequestContext,
    Path(project_id): Path<Uuid>,
    Json(req): Json<BatchDeleteTasksRequest>,
) -> Result<Response, ApiError> {
    let project_id = project_id.into_inner();
    if req.ids.is_empty() {
        return Err(ApiError::bad_request(
            "validation.empty_ids",
            "At least one ID is required",
        ));
    }

    let pool = state.local_auth.pool();
    let batch_id = Uuid::new_v7().into_inner();
    let ids: Vec<_> = req.ids.iter().map(|id| id.into_inner()).collect();

    match tasks::batch_soft_delete_tasks(pool, &ids, batch_id).await {
        Ok(count) => {
            // Log activity for batch operation
            activity::log_activity_reported(
                pool,
                activity::LogActivityParams {
                    user_id: Some(user.user_id.0.into_inner()),
                    action: "batch_delete",
                    resource_type: "task",
                    resource_id: batch_id,
                    details: Some(serde_json::json!({
                        "count": count,
                        "ids": req.ids,
                        "project_id": project_id.to_string()
                    })),
                    correlation_id: Some(ctx.request_id()),
                    ip_address: None,
                },
            )
            .await;

            Ok(Json(serde_json::json!({ "ok": true, "deleted": count })).into_response())
        }
        Err(e) => {
            tracing::error!("Failed to batch delete tasks: {}", e);
            Err(crate::db_errors::internal_with_diagnostics(
                "tasks.batch_delete_failed",
                "Failed to batch delete tasks",
                &e,
            )
            .with_context(serde_json::json!({
                "operation": "tasks.batch_delete",
                "project_id": project_id,
                "batch_id": batch_id,
                "count": ids.len()
            })))
        }
    }
}

/// Batch update task status.
///
/// POST /v1/admin/projects/:project_id/tasks:batch-update
pub async fn batch_update_task_status(
    AdminUser(user): AdminUser,
    State(state): State<AppState>,
    ctx: RequestContext,
    Path(project_id): Path<Uuid>,
    Json(req): Json<BatchUpdateTaskStatusRequest>,
) -> Result<Response, ApiError> {
    let project_id = project_id.into_inner();
    if req.ids.is_empty() {
        return Err(ApiError::bad_request(
            "validation.empty_ids",
            "At least one ID is required",
        ));
    }

    // Validate status value
    let valid_statuses = ["pending", "in_progress", "completed", "cancelled"];
    if !valid_statuses.contains(&req.status.as_str()) {
        return Err(ApiError::bad_request(
            "validation.invalid_status",
            "Invalid status value",
        ));
    }

    let pool = state.local_auth.pool();
    let ids: Vec<_> = req.ids.iter().map(|id| id.into_inner()).collect();

    match tasks::batch_update_task_status(pool, &ids, &req.status).await {
        Ok(count) => {
            // Log activity for batch operation
            activity::log_activity_reported(
                pool,
                activity::LogActivityParams {
                    user_id: Some(user.user_id.0.into_inner()),
                    action: "batch_update",
                    resource_type: "task",
                    resource_id: Uuid::new_v7().into_inner(),
                    details: Some(serde_json::json!({
                        "count": count,
                        "ids": req.ids,
                        "status": req.status,
                        "project_id": project_id.to_string()
                    })),
                    correlation_id: Some(ctx.request_id()),
                    ip_address: None,
                },
            )
            .await;

            Ok(Json(serde_json::json!({ "ok": true, "updated": count })).into_response())
        }
        Err(e) => {
            tracing::error!("Failed to batch update task status: {}", e);
            Err(crate::db_errors::internal_with_diagnostics(
                "tasks.batch_update_status_failed",
                "Failed to batch update task status",
                &e,
            )
            .with_context(serde_json::json!({
                "operation": "tasks.batch_update_status",
                "project_id": project_id,
                "count": ids.len(),
                "status": &req.status
            })))
        }
    }
}
