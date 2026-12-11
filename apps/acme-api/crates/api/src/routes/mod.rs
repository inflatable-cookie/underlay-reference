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
//! Cross-cutting policy (version header, CSRF) lives in [`middleware`] and is
//! layered above the merged router by `main.rs`, so it applies uniformly
//! rather than per family.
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

/// Build the API router from the already-resolved environment and the
/// `web.cors.allowed_origins` list.
pub fn build_router_for_environment(
    environment: Environment,
    allowed_origins: &[String],
) -> Router<AppState> {
    // Underlay CORS policy:
    // - `web.cors.allowed_origins` is the explicit allowlist
    // - in local dev an empty list mirrors the request origin
    // - credentials are allowed so cookie auth works without reworking CORS
    let cors = underlay_http::admin_cors_layer(environment, allowed_origins.to_vec());

    Router::new()
        .merge(runtime::build_runtime_router_for_environment(environment))
        .merge(shared::build_shared_router())
        .merge(front::build_front_router())
        .merge(admin::build_admin_router())
        .layer(cors)
}
