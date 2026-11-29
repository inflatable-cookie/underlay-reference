use super::*;

/// List one bounded page of versions for a media item.
///
/// GET /v1/admin/media/:media_id/versions
pub async fn list_versions(
    AdminUser(_user): AdminUser,
    State(state): State<AppState>,
    Path(media_id): Path<Uuid>,
    Query(params): Query<PagePaginationParams>,
) -> Result<Response, ApiError> {
    let pool = state.local_auth.pool();
    let mut params = params.clamped();
    params.page = params.page.max(1);
    params.limit = params.limit.max(1);

    match media::list_media_versions_page(pool, media_id, params.limit_i64(), params.offset_i64())
        .await
    {
        Ok((rows, total)) => {
            let mut items = Vec::with_capacity(rows.len());
            // conformance: allow row-enrichment-loop: bounded page uses per-version snapshot reads and tolerates individual read failures
            for row in rows {
                let renditions = media::list_media_renditions(pool, row.id)
                    .await
                    .unwrap_or_default();
                let dto = MediaVersionDto::from_row_with_urls(row, renditions, |key| {
                    state.blob_adapter.public_url(key)
                });
                items.push(dto);
            }
            Ok(Json(params.wrap_page_list(items, total as u64)).into_response())
        }
        Err(e) => {
            tracing::error!("Failed to list versions: {}", e);
            Err(crate::db_errors::internal_with_diagnostics(
                "media.list_versions_failed",
                "Failed to list versions",
                &e,
            )
            .with_context(json!({
                "operation": "media.list_versions",
                "media_id": media_id
            })))
        }
    }
}

/// Set a version as the current version.
///
/// POST /v1/admin/media/:media_id/versions/:version_id/activate
pub async fn activate_version(
    AdminUser(_user): AdminUser,
    State(state): State<AppState>,
    Path((media_id, version_id)): Path<(Uuid, Uuid)>,
) -> Result<Response, ApiError> {
    let pool = state.local_auth.pool();

    // Verify version exists, belongs to media, and is ready
    let version = match media::get_media_version(pool, version_id).await {
        Ok(Some(v)) if v.media_id == media_id => v,
        Ok(Some(_)) => {
            return Err(ApiError::bad_request(
                "version.wrong_media",
                "Version does not belong to this media",
            ))
        }
        Ok(None) => {
            return Err(ApiError::not_found(
                "version.not_found",
                "Version not found",
            ))
        }
        Err(e) => {
            tracing::error!("Failed to get version: {}", e);
            return Err(crate::db_errors::internal_with_diagnostics(
                "media.version_get_failed",
                "Failed to activate version",
                &e,
            )
            .with_context(json!({
                "operation": "media.activate_version",
                "media_id": media_id,
                "version_id": version_id
            })));
        }
    };

    if version.state != "ready" {
        return Err(ApiError::bad_request(
            "version.not_ready",
            "Version is not ready",
        ));
    }

    // Check if already current
    let media_row = match media::get_media(pool, media_id).await {
        Ok(Some(m)) => m,
        Ok(None) => {
            return Err(ApiError::not_found(
                "media.not_found",
                "Media item not found",
            ))
        }
        Err(e) => {
            tracing::error!("Failed to get media: {}", e);
            return Err(crate::db_errors::internal_with_diagnostics(
                "media.get_failed",
                "Failed to activate version",
                &e,
            )
            .with_context(json!({
                "operation": "media.activate_version",
                "media_id": media_id,
                "version_id": version_id
            })));
        }
    };

    if media_row.current_version_id == Some(version_id) {
        return Err(ApiError::bad_request(
            "version.already_current",
            "Version is already the current version",
        ));
    }

    match media::set_current_version(pool, media_id, version_id).await {
        Ok(()) => Ok(Json(json!({ "ok": true })).into_response()),
        Err(e) => {
            tracing::error!("Failed to set current version: {}", e);
            Err(crate::db_errors::internal_with_diagnostics(
                "media.set_current_version_failed",
                "Failed to activate version",
                &e,
            )
            .with_context(json!({
                "operation": "media.activate_version",
                "media_id": media_id,
                "version_id": version_id
            })))
        }
    }
}

/// Delete a specific version.
///
/// DELETE /v1/admin/media/:media_id/versions/:version_id
pub async fn delete_version(
    AdminUser(_user): AdminUser,
    State(state): State<AppState>,
    Path((media_id, version_id)): Path<(Uuid, Uuid)>,
) -> Result<Response, ApiError> {
    let pool = state.local_auth.pool();

    // Verify version exists and belongs to media
    let version = match media::get_media_version(pool, version_id).await {
        Ok(Some(v)) if v.media_id == media_id => v,
        Ok(Some(_)) => {
            return Err(ApiError::bad_request(
                "version.wrong_media",
                "Version does not belong to this media",
            ))
        }
        Ok(None) => {
            return Err(ApiError::not_found(
                "version.not_found",
                "Version not found",
            ))
        }
        Err(e) => {
            tracing::error!("Failed to get version: {}", e);
            return Err(crate::db_errors::internal_with_diagnostics(
                "media.version_get_failed",
                "Failed to delete version",
                &e,
            )
            .with_context(json!({
                "operation": "media.delete_version",
                "media_id": media_id,
                "version_id": version_id
            })));
        }
    };

    // Can't delete current version
    let media_row = match media::get_media(pool, media_id).await {
        Ok(Some(m)) => m,
        Ok(None) => {
            return Err(ApiError::not_found(
                "media.not_found",
                "Media item not found",
            ))
        }
        Err(e) => {
            tracing::error!("Failed to get media: {}", e);
            return Err(crate::db_errors::internal_with_diagnostics(
                "media.get_failed",
                "Failed to delete version",
                &e,
            )
            .with_context(json!({
                "operation": "media.delete_version",
                "media_id": media_id,
                "version_id": version_id
            })));
        }
    };

    if media_row.current_version_id == Some(version_id) {
        return Err(ApiError::bad_request(
            "version.is_current",
            "Cannot delete the current version",
        ));
    }

    if let Err(e) = super::upload::delete_version_blobs(state.blob_adapter.as_ref(), &version).await
    {
        return Err(super::upload::blob_cleanup_error(
            e,
            "media.delete_version",
            media_id,
            Some(version_id),
        ));
    }

    match media::delete_media_version(pool, version_id).await {
        Ok(()) => Ok(Json(json!({ "ok": true })).into_response()),
        Err(e) => {
            tracing::error!("Failed to delete version: {}", e);
            Err(crate::db_errors::internal_with_diagnostics(
                "media.delete_version_failed",
                "Failed to delete version",
                &e,
            )
            .with_context(json!({
                "operation": "media.delete_version",
                "media_id": media_id,
                "version_id": version_id
            })))
        }
    }
}
