//! Project admin routes.
//!
//! Demonstrates:
//! - Filtering by category, status
//! - Sorting by name, weight, dates
//! - List with task counts
//! - Soft delete

use axum::{
    extract::{Path, Query, State},
    http::HeaderMap,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use nightfire::NightfireValue;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use underlay_http::{context::RequestContext, query::QueryParams, ApiError};

use acme_core::Uuid;
use acme_db::{activity, categories, tasks};
use serde_json::json;

use crate::routes::admin::freshness::{
    build_etag_cache_headers, detail_etag, if_match_mismatch, maybe_not_modified,
    precondition_failed_error,
};
use crate::routes::admin::reorder_conflict::reorder_conflict_error;
use crate::routes::project_description::{
    clear_project_description_media_usage_for_projects, prepare_project_description,
    sync_project_description_media_usage,
};
use crate::state::{AdminUser, AppState};

// ============================================================================
// DTOs
// ============================================================================

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct ProjectTaskSummaryResponse {
    pub total: i64,
    pub completed: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct ProjectResponse {
    pub id: String,
    pub owner_id: String,
    pub category_id: Option<String>,
    pub category_name: Option<String>,
    pub name: String,
    pub description: Option<Value>,
    pub status: String,
    pub weight: i32,
    pub task_summary: ProjectTaskSummaryResponse,
    pub created_at: String,
    pub updated_at: String,
}

impl ProjectResponse {
    fn from_row(
        row: tasks::ProjectRow,
        category_name: Option<String>,
        task_summary: tasks::ProjectTaskSummary,
    ) -> Self {
        Self {
            id: row.id.to_string(),
            owner_id: row.owner_id.to_string(),
            category_id: row.category_id.map(|id| id.to_string()),
            category_name,
            name: row.name,
            description: row.description,
            status: row.status,
            weight: row.weight,
            task_summary: ProjectTaskSummaryResponse {
                total: task_summary.total,
                completed: task_summary.completed,
            },
            created_at: row.created_at.to_rfc3339(),
            updated_at: row.updated_at.to_rfc3339(),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct ProjectWithCountsResponse {
    pub id: String,
    pub owner_id: String,
    pub category_id: Option<String>,
    pub category_name: Option<String>,
    pub name: String,
    pub description: Option<Value>,
    pub status: String,
    pub weight: i32,
    pub created_at: String,
    pub updated_at: String,
    pub task_count: i64,
    pub completed_task_count: i64,
}

impl From<tasks::ProjectWithCountsRow> for ProjectWithCountsResponse {
    fn from(row: tasks::ProjectWithCountsRow) -> Self {
        Self {
            id: row.id.to_string(),
            owner_id: row.owner_id.to_string(),
            category_id: row.category_id.map(|id| id.to_string()),
            category_name: row.category_name,
            name: row.name,
            description: row.description,
            status: row.status,
            weight: row.weight,
            created_at: row.created_at.to_rfc3339(),
            updated_at: row.updated_at.to_rfc3339(),
            task_count: row.task_count,
            completed_task_count: row.completed_task_count,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct CreateProjectRequest {
    pub name: String,
    pub description: Option<NightfireValue>,
    pub category_id: Option<Uuid>,
    pub owner_id: Option<Uuid>, // Admin can create for other users
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct UpdateProjectRequest {
    pub name: Option<String>,
    pub description: Option<Option<NightfireValue>>,
    pub status: Option<String>,
    pub category_id: Option<Option<Uuid>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct ReorderRequest {
    pub ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct BatchDeleteRequest {
    pub ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct ListProjectsQuery {
    #[serde(flatten)]
    pub query: QueryParams,
    pub page: Option<u32>,
    pub limit: Option<u32>,
}

// ============================================================================
// Handlers
// ============================================================================

/// List projects with counts (admin).
///
/// Supports filtering and sorting via query parameters:
/// - `sort=name:asc,weight:desc,category_name:asc`
/// - `filter[category_id]=<uuid>`
/// - `filter[status]=active`
/// - `filter[owner_id]=<uuid>`
pub async fn list_projects(
    AdminUser(_user): AdminUser,
    State(state): State<AppState>,
    axum::extract::RawQuery(raw_query): axum::extract::RawQuery,
    Query(params): Query<ListProjectsQuery>,
) -> Result<Response, ApiError> {
    QueryParams::from_query_string_strict(raw_query.as_deref().unwrap_or_default())?;
    let pool = state.local_auth.pool();
    let page = params.page.unwrap_or(1).max(1);
    let limit = params.limit.unwrap_or(20).clamp(1, 100);
    let offset = (page.saturating_sub(1) * limit) as i64;

    match tasks::list_projects_admin(pool, &params.query, limit as i64, offset).await {
        Ok(projects) => {
            let response: Vec<ProjectWithCountsResponse> =
                projects.data.into_iter().map(Into::into).collect();
            Ok(Json(underlay_http::PageList {
                data: response,
                total: projects.total as u64,
                has_more: projects.has_more,
            })
            .into_response())
        }
        Err(e) => {
            tracing::error!("Failed to list projects: {}", e);
            Err(crate::db_errors::internal_with_diagnostics(
                "projects.list_failed",
                "Failed to list projects",
                &e,
            )
            .with_context(serde_json::json!({
                "operation": "projects.list"
            })))
        }
    }
}

/// Get a single project (admin).
pub async fn get_project(
    AdminUser(_user): AdminUser,
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(project_id): Path<Uuid>,
) -> Result<Response, ApiError> {
    let pool = state.local_auth.pool();
    let project_id = project_id.into_inner();

    match tasks::get_project_admin(pool, project_id).await {
        Ok(Some(project)) => {
            let category_name = match project.category_id {
                Some(category_id) => categories::get_category(pool, category_id)
                    .await
                    .ok()
                    .flatten()
                    .map(|category| category.name),
                None => None,
            };
            let task_summary = tasks::get_project_task_summary(pool, project_id)
                .await
                .map_err(|e| {
                    crate::db_errors::internal_with_diagnostics(
                        "projects.get_failed",
                        "Failed to get project",
                        &e,
                    )
                    .with_context(serde_json::json!({
                        "operation": "projects.get_task_summary",
                        "project_id": project_id
                    }))
                })?;
            let etag = detail_etag(
                "project",
                &project.id.to_string(),
                &project.updated_at.to_rfc3339(),
            );
            if let Some(not_modified) = maybe_not_modified(&headers, &etag) {
                return Ok(not_modified);
            }
            let response = ProjectResponse::from_row(project, category_name, task_summary);
            let response_headers = build_etag_cache_headers(&etag);
            Ok((
                response_headers,
                Json(serde_json::json!({ "data": response })),
            )
                .into_response())
        }
        Ok(None) => Err(
            ApiError::not_found("projects.not_found", "Project not found").with_context(
                serde_json::json!({
                    "operation": "projects.get",
                    "project_id": project_id
                }),
            ),
        ),
        Err(e) => {
            tracing::error!("Failed to get project: {}", e);
            Err(crate::db_errors::internal_with_diagnostics(
                "projects.get_failed",
                "Failed to get project",
                &e,
            )
            .with_context(serde_json::json!({
                "operation": "projects.get",
                "project_id": project_id
            })))
        }
    }
}

/// Create a project (admin).
///
/// Admin can create projects for any user by specifying `ownerId`.
/// If not specified, the project is created for the admin user.
pub async fn create_project(
    AdminUser(user): AdminUser,
    State(state): State<AppState>,
    ctx: RequestContext,
    Json(req): Json<CreateProjectRequest>,
) -> Result<Response, ApiError> {
    let pool = state.local_auth.pool();
    let project_id = Uuid::new_v7().into_inner();
    let owner_id = req
        .owner_id
        .map(|id| id.into_inner())
        .unwrap_or_else(|| user.user_id.0.into_inner());
    let prepared_description = prepare_project_description(req.description)?;
    let description = prepared_description.as_ref().map(|value| value.json());

    match tasks::create_project(
        pool,
        project_id,
        owner_id,
        &req.name,
        description,
        req.category_id.map(|id| id.into_inner()),
    )
    .await
    {
        Ok(project) => {
            let task_summary = tasks::get_project_task_summary(pool, project_id)
                .await
                .map_err(|e| {
                    crate::db_errors::internal_with_diagnostics(
                        "projects.create_failed",
                        "Failed to create project",
                        &e,
                    )
                    .with_context(serde_json::json!({
                        "operation": "projects.create_task_summary",
                        "project_id": project_id
                    }))
                })?;
            sync_project_description_media_usage(
                pool,
                project_id,
                prepared_description.as_ref().map(|value| value.value()),
            )
            .await?;

            // Log activity
            activity::log_activity_reported(
                pool,
                activity::LogActivityParams {
                    user_id: Some(user.user_id.0.into_inner()),
                    action: "create",
                    resource_type: "project",
                    resource_id: project_id,
                    details: Some(serde_json::json!({ "name": req.name })),
                    correlation_id: Some(ctx.request_id()),
                    ip_address: None,
                },
            )
            .await;

            let response = ProjectResponse::from_row(project, None, task_summary);
            Ok((
                StatusCode::CREATED,
                Json(serde_json::json!({ "data": response })),
            )
                .into_response())
        }
        Err(e) => {
            tracing::error!("Failed to create project: {}", e);
            Err(crate::db_errors::internal_with_diagnostics(
                "projects.create_failed",
                "Failed to create project",
                &e,
            )
            .with_context(serde_json::json!({
                "operation": "projects.create",
                "owner_id": owner_id,
                "category_id": req.category_id.map(|id| id.into_inner()),
                "name": &req.name
            })))
        }
    }
}

/// Update a project (admin).
pub async fn update_project(
    AdminUser(user): AdminUser,
    State(state): State<AppState>,
    headers: HeaderMap,
    ctx: RequestContext,
    Path(project_id): Path<Uuid>,
    Json(req): Json<UpdateProjectRequest>,
) -> Result<Response, ApiError> {
    let pool = state.local_auth.pool();
    let pid = project_id.into_inner();
    let prepared_description = match req.description {
        Some(description) => Some(prepare_project_description(description)?),
        None => None,
    };
    let description = prepared_description
        .as_ref()
        .map(|entry| entry.as_ref().map(|value| value.json()));

    let current = match tasks::get_project_admin(pool, pid).await {
        Ok(Some(project)) => project,
        Ok(None) => {
            return Err(
                ApiError::not_found("projects.not_found", "Project not found").with_context(
                    serde_json::json!({
                        "operation": "projects.update",
                        "project_id": pid
                    }),
                ),
            );
        }
        Err(e) => {
            tracing::error!("Failed to load current project before update: {}", e);
            return Err(crate::db_errors::internal_with_diagnostics(
                "projects.update_failed",
                "Failed to update project",
                &e,
            )
            .with_context(serde_json::json!({
                "operation": "projects.update",
                "project_id": pid
            })));
        }
    };

    let current_etag = detail_etag(
        "project",
        &current.id.to_string(),
        &current.updated_at.to_rfc3339(),
    );
    if if_match_mismatch(&headers, &current_etag) {
        return Err(precondition_failed_error().with_context(serde_json::json!({
            "operation": "projects.update",
            "project_id": pid
        })));
    }

    match tasks::update_project(
        pool,
        pid,
        req.name.as_deref(),
        description,
        req.status.as_deref(),
        req.category_id
            .as_ref()
            .map(|opt| opt.as_ref().map(|id| id.into_inner())),
    )
    .await
    {
        Ok(Some(project)) => {
            let task_summary = tasks::get_project_task_summary(pool, pid)
                .await
                .map_err(|e| {
                    crate::db_errors::internal_with_diagnostics(
                        "projects.update_failed",
                        "Failed to update project",
                        &e,
                    )
                    .with_context(serde_json::json!({
                        "operation": "projects.update_task_summary",
                        "project_id": pid
                    }))
                })?;
            if let Some(prepared_description) = prepared_description.as_ref() {
                sync_project_description_media_usage(
                    pool,
                    pid,
                    prepared_description.as_ref().map(|value| value.value()),
                )
                .await?;
            }

            // Log activity
            activity::log_activity_reported(
                pool,
                activity::LogActivityParams {
                    user_id: Some(user.user_id.0.into_inner()),
                    action: "update",
                    resource_type: "project",
                    resource_id: pid,
                    details: Some(serde_json::json!({ "name": project.name })),
                    correlation_id: Some(ctx.request_id()),
                    ip_address: None,
                },
            )
            .await;

            let response = ProjectResponse::from_row(project, None, task_summary);
            let etag = detail_etag("project", &response.id, &response.updated_at);
            let response_headers = build_etag_cache_headers(&etag);
            Ok((
                response_headers,
                Json(serde_json::json!({ "data": response })),
            )
                .into_response())
        }
        Ok(None) => Err(
            ApiError::not_found("projects.not_found", "Project not found").with_context(
                serde_json::json!({
                    "operation": "projects.update",
                    "project_id": pid
                }),
            ),
        ),
        Err(e) => {
            tracing::error!("Failed to update project: {}", e);
            Err(crate::db_errors::internal_with_diagnostics(
                "projects.update_failed",
                "Failed to update project",
                &e,
            )
            .with_context(serde_json::json!({
                "operation": "projects.update",
                "project_id": pid
            })))
        }
    }
}

/// Soft delete a project (admin).
pub async fn soft_delete_project(
    AdminUser(user): AdminUser,
    State(state): State<AppState>,
    ctx: RequestContext,
    Path(project_id): Path<Uuid>,
) -> Result<Response, ApiError> {
    let pool = state.local_auth.pool();
    let batch_id = Uuid::new_v7().into_inner();
    let pid = project_id.into_inner();

    match tasks::soft_delete_project(pool, pid, batch_id).await {
        Ok(true) => {
            sync_project_description_media_usage(pool, pid, None).await?;

            // Log activity
            activity::log_activity_reported(
                pool,
                activity::LogActivityParams {
                    user_id: Some(user.user_id.0.into_inner()),
                    action: "delete",
                    resource_type: "project",
                    resource_id: pid,
                    details: None,
                    correlation_id: Some(ctx.request_id()),
                    ip_address: None,
                },
            )
            .await;

            Ok(StatusCode::NO_CONTENT.into_response())
        }
        Ok(false) => Err(
            ApiError::not_found("projects.not_found", "Project not found").with_context(
                serde_json::json!({
                    "operation": "projects.soft_delete",
                    "project_id": pid
                }),
            ),
        ),
        Err(e) => {
            tracing::error!("Failed to soft delete project: {}", e);
            Err(crate::db_errors::internal_with_diagnostics(
                "projects.soft_delete_failed",
                "Failed to delete project",
                &e,
            )
            .with_context(serde_json::json!({
                "operation": "projects.soft_delete",
                "project_id": pid,
                "batch_id": batch_id
            })))
        }
    }
}

/// Restore a soft-deleted project (admin).
pub async fn restore_project(
    AdminUser(user): AdminUser,
    State(state): State<AppState>,
    ctx: RequestContext,
    Path(project_id): Path<Uuid>,
) -> Result<Response, ApiError> {
    let pool = state.local_auth.pool();
    let pid = project_id.into_inner();

    match tasks::restore_project(pool, pid).await {
        Ok(Some(project)) => {
            let task_summary = tasks::get_project_task_summary(pool, pid)
                .await
                .map_err(|e| {
                    crate::db_errors::internal_with_diagnostics(
                        "projects.restore_failed",
                        "Failed to restore project",
                        &e,
                    )
                    .with_context(serde_json::json!({
                        "operation": "projects.restore_task_summary",
                        "project_id": pid
                    }))
                })?;
            let description = project
                .description
                .clone()
                .and_then(|value| serde_json::from_value(value).ok());
            sync_project_description_media_usage(pool, pid, description.as_ref()).await?;

            // Log activity
            activity::log_activity_reported(
                pool,
                activity::LogActivityParams {
                    user_id: Some(user.user_id.0.into_inner()),
                    action: "restore",
                    resource_type: "project",
                    resource_id: pid,
                    details: Some(serde_json::json!({ "name": project.name })),
                    correlation_id: Some(ctx.request_id()),
                    ip_address: None,
                },
            )
            .await;

            let response = ProjectResponse::from_row(project, None, task_summary);
            Ok(Json(serde_json::json!({ "data": response })).into_response())
        }
        Ok(None) => Err(
            ApiError::not_found("projects.not_found", "Project not found").with_context(
                serde_json::json!({
                    "operation": "projects.restore",
                    "project_id": pid
                }),
            ),
        ),
        Err(e) => {
            tracing::error!("Failed to restore project: {}", e);
            Err(crate::db_errors::internal_with_diagnostics(
                "projects.restore_failed",
                "Failed to restore project",
                &e,
            )
            .with_context(serde_json::json!({
                "operation": "projects.restore",
                "project_id": pid
            })))
        }
    }
}

/// Reorder projects.
pub async fn reorder_projects(
    AdminUser(_user): AdminUser,
    State(state): State<AppState>,
    Json(req): Json<ReorderRequest>,
) -> Result<Response, ApiError> {
    let pool = state.local_auth.pool();
    let ids: Vec<_> = req.ids.iter().map(|id| id.into_inner()).collect();

    match tasks::reorder_projects(pool, &ids).await {
        Ok(result) => map_reorder_projects_result(ids.len(), result),
        Err(e) => {
            tracing::error!("Failed to reorder projects: {}", e);
            Err(crate::db_errors::internal_with_diagnostics(
                "projects.reorder_failed",
                "Failed to reorder projects",
                &e,
            )
            .with_context(serde_json::json!({
                "operation": "projects.reorder",
                "count": ids.len()
            })))
        }
    }
}

// ApiError is the canonical error type here; boxing it would force
// map_err at every `?` call site (matches underlay-http house style).
#[allow(clippy::result_large_err)]
fn map_reorder_projects_result(
    submitted_count: usize,
    result: tasks::ReorderProjectsResult,
) -> Result<Response, ApiError> {
    if !result.missing_from_submission.is_empty() || !result.not_found.is_empty() {
        let added_ids: Vec<String> = result
            .missing_from_submission
            .iter()
            .map(ToString::to_string)
            .collect();
        let removed_ids: Vec<String> = result.not_found.iter().map(ToString::to_string).collect();

        return Err(reorder_conflict_error(
            "projects.reorder_conflict",
            "projects.reorder",
            submitted_count,
            added_ids,
            removed_ids,
            serde_json::json!({}),
        ));
    }

    Ok(
        Json(serde_json::json!({ "ok": true, "reordered_count": result.reordered_count }))
            .into_response(),
    )
}

#[cfg(test)]
#[path = "../../tests/routes/admin/projects_tests.rs"]
mod tests;

/// Batch delete projects.
///
/// POST /v1/admin/projects:batch-delete
pub async fn batch_delete_projects(
    AdminUser(user): AdminUser,
    State(state): State<AppState>,
    ctx: RequestContext,
    Json(req): Json<BatchDeleteRequest>,
) -> Result<Response, ApiError> {
    if req.ids.is_empty() {
        return Err(ApiError::bad_request(
            "validation.empty_ids",
            "At least one ID is required",
        ));
    }

    let pool = state.local_auth.pool();
    let batch_id = Uuid::new_v7().into_inner();
    let ids: Vec<_> = req.ids.iter().map(|id| id.into_inner()).collect();

    match tasks::batch_soft_delete_projects(pool, &ids, batch_id).await {
        Ok(count) => {
            clear_project_description_media_usage_for_projects(pool, &ids).await?;

            // Log activity for batch operation
            activity::log_activity_reported(
                pool,
                activity::LogActivityParams {
                    user_id: Some(user.user_id.0.into_inner()),
                    action: "batch_delete",
                    resource_type: "project",
                    resource_id: batch_id,
                    details: Some(json!({ "count": count, "ids": req.ids })),
                    correlation_id: Some(ctx.request_id()),
                    ip_address: None,
                },
            )
            .await;

            Ok(Json(json!({ "ok": true, "deleted": count })).into_response())
        }
        Err(e) => {
            tracing::error!("Failed to batch delete projects: {}", e);
            Err(crate::db_errors::internal_with_diagnostics(
                "projects.batch_delete_failed",
                "Failed to batch delete projects",
                &e,
            )
            .with_context(serde_json::json!({
                "operation": "projects.batch_delete",
                "count": ids.len(),
                "batch_id": batch_id
            })))
        }
    }
}
