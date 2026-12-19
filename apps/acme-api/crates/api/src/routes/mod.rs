//! HTTP route assembly for the Acme API.
//!
//! One root builder merges four explicit families, each owning its own module
//! so route placement is visible in the source layout rather than inferred
//! from path strings:
//!
//! - [`runtime`] — health, favicon, OpenAPI/Swagger. Operational, unauthenticated,
//!   exempt from the business version header.
//! - [`shared`] — auth and account. Used by more than one client surface.
//! - [`front`] — authenticated product-user project and task routes.
//! - [`admin`] — `AdminUser`-gated operator routes under `/v1/admin/*`.
//!
//! Public paths are unchanged by this layout. A family is expressed by which
//! builder registers a route, not by rewriting its URL to match a file name.
//!
//! Cross-cutting policy (version header, CSRF, CORS) lives in [`middleware`]
//! and is layered above the merged router by [`apply_policy_layers`], so it
//! applies uniformly rather than per family. CORS is the outermost of those
//! layers: a version or CSRF rejection must still carry CORS headers or the
//! browser hides the real error behind "Failed to fetch".
//!
//! `project_description` is shared handler support used by both the front and
//! admin families. It registers no routes and so belongs to no family.

use axum::Router;
use underlay_http::observability::Environment;

use crate::state::AppState;

mod admin;
mod front;
pub mod middleware;
mod project_description;
pub mod runtime;
pub mod shared;

pub use middleware::{
    api_version_middleware, csrf_protection_middleware, is_versioned_business_path,
    ApiVersionState, CsrfState,
};

/// Layer the cross-cutting policy over a router: API version, CSRF, and CORS.
///
/// CORS is applied last here — axum layers run in reverse application order,
/// so the last layer added is the outermost and sees every response,
/// including the rejections the version and CSRF checks produce. A browser
/// must be able to read those errors; a rejection without CORS headers
/// surfaces only as an opaque "Failed to fetch".
///
/// `main.rs` and the middleware tests both build through this function, so
/// the ordering the tests cover is the ordering production runs.
pub fn apply_policy_layers<S>(
    router: Router<S>,
    environment: Environment,
    allowed_origins: &[String],
    csrf: CsrfState,
    versions: ApiVersionState,
) -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    // Underlay CORS policy:
    // - `web.cors.allowed_origins` is the explicit allowlist
    // - in local dev an empty list mirrors the request origin
    // - credentials are allowed so cookie auth works without reworking CORS
    let cors = underlay_http::admin_cors_layer(environment, allowed_origins.to_vec());

    router
        .layer(axum::middleware::from_fn_with_state(
            versions,
            api_version_middleware,
        ))
        .layer(axum::middleware::from_fn_with_state(
            csrf,
            csrf_protection_middleware,
        ))
        .layer(cors)
}

/// Build the API router from the already-resolved environment.
///
/// The route families only — cross-cutting policy (version, CSRF, CORS) is
/// layered over this by [`apply_policy_layers`], never here, so CORS cannot
/// end up underneath a layer that rejects the request.
pub fn build_router_for_environment(environment: Environment) -> Router<AppState> {
    Router::new()
        .merge(runtime::build_runtime_router_for_environment(environment))
        .merge(shared::build_shared_router())
        .merge(front::build_front_router())
        .merge(admin::build_admin_router())
}
