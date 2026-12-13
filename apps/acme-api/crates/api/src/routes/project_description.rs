use nightfire::NightfireValue;
use underlay_http::ApiError;
use underlay_storage::media::MediaUsageProvenanceKind;
use uuid::Uuid;

use crate::nightfire::{
    notes::build_notes_media_registry, prepare_nightfire_value, sync_nightfire_block_media_usage,
    PreparedNightfireValue,
};
use acme_db::media;

// ApiError is the canonical error type here; boxing it would force
// map_err at every `?` call site (matches underlay-http house style).
#[allow(clippy::result_large_err)]
pub(crate) fn prepare_project_description(
    description: Option<NightfireValue>,
) -> Result<Option<PreparedNightfireValue>, ApiError> {
    prepare_nightfire_value(
        description,
        "projects.description.serialize",
        "projects.description_serialize_failed",
        "Failed to serialize project description",
    )
}

pub(crate) async fn sync_project_description_media_usage(
    pool: &acme_db::DbPool,
    project_id: Uuid,
    description: Option<&NightfireValue>,
) -> Result<(), ApiError> {
    let repo = media::AcmeMediaUsageSyncRepo::new(pool);
    sync_nightfire_block_media_usage(
        &repo,
        "project",
        project_id,
        "description",
        description,
        MediaUsageProvenanceKind::ContentSync,
        build_notes_media_registry(),
        "projects.description_media_sync_failed",
        "Failed to sync project description media usage",
        "projects.description_media_clear_failed",
        "Failed to clear project description media usage",
    )
    .await
}

/// Clear project description media usage for many projects in one statement.
///
/// Batch delete removes a caller-supplied set of projects at once, so clearing
/// their usage edges one project at a time would fetch and remove each
/// project's edges separately.
pub(crate) async fn clear_project_description_media_usage_for_projects(
    pool: &acme_db::DbPool,
    project_ids: &[Uuid],
) -> Result<(), ApiError> {
    media::clear_media_usage_edges_for_owners(
        pool,
        "project",
        project_ids,
        &MediaUsageProvenanceKind::ContentSync,
    )
    .await
    .map(|_| ())
    .map_err(|err| {
        ApiError::internal(
            "projects.description_media_clear_failed",
            "Failed to clear project description media usage",
        )
        .with_context(serde_json::json!({
            "operation": "project.description.clear",
            "used_by_type": "project",
            "owner_field": "description",
            "project_count": project_ids.len(),
            "error": err.to_string()
        }))
    })
}
