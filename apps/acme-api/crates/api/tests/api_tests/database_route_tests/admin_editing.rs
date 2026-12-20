use super::{json_body, test_state};
use acme_api::routes;
use acme_db::{media, tasks};
use acme_test_utils::{
    fixtures::{
        create_test_admin, create_test_category, create_test_project, create_test_task,
        create_test_user, CreateProjectOptions, CreateUserOptions,
    },
    setup_test_db, TestDb,
};
use axum::{
    body::Body,
    http::{header, request, Method, Request, StatusCode},
    Router,
};
use serde_json::json;
use tower::util::ServiceExt;
use underlay_http::observability::Environment;
use uuid::Uuid;

async fn admin_app(db: &TestDb) -> (Router, Uuid) {
    let admin = create_test_admin(db.pool()).await;
    let state = test_state(db.pool_clone(), acme_core::Uuid(admin.id)).await;
    let app = routes::build_router_for_environment(Environment::Test).with_state(state);
    (app, admin.id)
}

fn admin_request(path: &str) -> request::Builder {
    Request::builder()
        .uri(path)
        .header(header::AUTHORIZATION, "Bearer admin-route-test-token")
}

async fn assert_filtered_ids(app: &Router, path: &str, expected: &[Uuid]) {
    let response = app
        .clone()
        .oneshot(admin_request(path).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let body = json_body(response).await;
    assert_eq!(status, StatusCode::OK, "{path}: {body}");
    let ids: Vec<Uuid> = body["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["id"].as_str().unwrap().parse().unwrap())
        .collect();
    assert_eq!(ids, expected, "{path}");
    assert_eq!(body["total"], expected.len(), "{path}");
}

#[tokio::test]
#[ignore = "requires disposable Postgres; run effigy dev:test"]
async fn expression_filters_return_matching_rows_and_empty_pages() {
    let db = setup_test_db().await;
    let (app, admin_id) = admin_app(&db).await;
    let owner = create_test_user(
        db.pool(),
        CreateUserOptions {
            display_name: Some("Searchable Writer".into()),
            ..Default::default()
        },
    )
    .await;
    let category = create_test_category(db.pool(), Default::default()).await;
    let project = create_test_project(
        db.pool(),
        owner.id,
        CreateProjectOptions {
            category_id: Some(category.id),
            ..Default::default()
        },
    )
    .await;
    let other_project = create_test_project(db.pool(), admin_id, Default::default()).await;
    let task = create_test_task(db.pool(), project.id, Default::default()).await;
    let missing_id = Uuid::new_v4();

    for (path, matching_value, missing_value, id) in [
        (
            "/v1/admin/users?filter%5Bquery%5D%5Blike%5D=".to_string(),
            "%25searchable%25".to_string(),
            "%25missing-writer%25".to_string(),
            owner.id,
        ),
        (
            "/v1/admin/projects?filter%5Bcategory_id%5D=".to_string(),
            category.id.to_string(),
            missing_id.to_string(),
            project.id,
        ),
        (
            "/v1/admin/projects?filter%5Bowner_id%5D=".to_string(),
            owner.id.to_string(),
            missing_id.to_string(),
            project.id,
        ),
        (
            format!(
                "/v1/admin/projects/{}/tasks?variant=all&filter%5Bproject_id%5D=",
                project.id
            ),
            project.id.to_string(),
            other_project.id.to_string(),
            task.id,
        ),
    ] {
        assert_filtered_ids(&app, &format!("{path}{matching_value}"), &[id]).await;
        assert_filtered_ids(&app, &format!("{path}{missing_value}"), &[]).await;
    }

    db.cleanup().await;
}

#[tokio::test]
#[ignore = "requires disposable Postgres; run effigy dev:test"]
async fn editing_accepts_current_etags_and_rejects_previous_etags() {
    let db = setup_test_db().await;
    let (app, admin_id) = admin_app(&db).await;
    let user = create_test_user(db.pool(), Default::default()).await;
    let category = create_test_category(db.pool(), Default::default()).await;
    let project = create_test_project(db.pool(), user.id, Default::default()).await;
    let task = create_test_task(db.pool(), project.id, Default::default()).await;
    let label = tasks::create_label(db.pool(), Uuid::new_v4(), project.id, "Original", "#123456")
        .await
        .unwrap();
    let media = media::create_media(
        db.pool(),
        Uuid::new_v4(),
        "image",
        "public",
        "Original",
        None,
        Some(admin_id),
    )
    .await
    .unwrap();

    for (path, method, payload) in [
        (
            format!("/v1/admin/projects/{}", project.id),
            Method::PATCH,
            json!({ "name": "Edited project" }),
        ),
        (
            format!("/v1/admin/projects/{}/tasks/{}", project.id, task.id),
            Method::PATCH,
            json!({ "title": "Edited task" }),
        ),
        (
            format!("/v1/admin/projects/{}/labels/{}", project.id, label.id),
            Method::PATCH,
            json!({ "name": "Edited label" }),
        ),
        (
            format!("/v1/admin/users/{}", user.id),
            Method::PUT,
            json!({ "display_name": "Edited user" }),
        ),
        (
            format!("/v1/admin/categories/{}", category.id),
            Method::PATCH,
            json!({ "name": "Edited category" }),
        ),
        (
            format!("/v1/admin/media/{}", media.id),
            Method::PUT,
            json!({ "title": "Edited media", "visibility": "public" }),
        ),
    ] {
        let detail = app
            .clone()
            .oneshot(admin_request(&path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(detail.status(), StatusCode::OK, "{path}");
        let etag = detail.headers().get(header::ETAG).unwrap();
        assert!(etag.to_str().unwrap().starts_with('"'), "{path}: {etag:?}");

        for expected in [StatusCode::OK, StatusCode::PRECONDITION_FAILED] {
            let response = app
                .clone()
                .oneshot(
                    admin_request(&path)
                        .method(method.clone())
                        .header(header::IF_MATCH, etag)
                        .header(header::CONTENT_TYPE, "application/json")
                        .body(Body::from(payload.to_string()))
                        .unwrap(),
                )
                .await
                .unwrap();
            let status = response.status();
            let body = json_body(response).await;
            assert_eq!(status, expected, "{method} {path}: {body}");
        }
    }

    db.cleanup().await;
}

#[tokio::test]
#[ignore = "requires disposable Postgres; run effigy dev:test"]
async fn category_status_round_trips_through_create_and_edit() {
    let db = setup_test_db().await;
    let (app, _admin_id) = admin_app(&db).await;

    for initial_active in [true, false] {
        let slug = format!("status-{}-{}", initial_active, Uuid::new_v4().simple());
        let create_response = app
            .clone()
            .oneshot(
                admin_request("/v1/admin/categories")
                    .method(Method::POST)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        json!({
                            "name": format!("Status {initial_active}"),
                            "slug": slug,
                            "is_active": initial_active,
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(create_response.status(), StatusCode::CREATED);
        let created = json_body(create_response).await;
        assert_eq!(created["data"]["is_active"], initial_active);

        let category_id = created["data"]["id"].as_str().unwrap();
        let detail_path = format!("/v1/admin/categories/{category_id}");

        // Edit without toggling status preserves initial_active
        let keep_response = app
            .clone()
            .oneshot(
                admin_request(&detail_path)
                    .method(Method::PATCH)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        json!({
                            "name": format!("Status {initial_active} renamed"),
                            "is_active": initial_active,
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(keep_response.status(), StatusCode::OK);
        let kept = json_body(keep_response).await;
        assert_eq!(kept["data"]["is_active"], initial_active);

        // Toggle status to the opposite value
        let toggled_active = !initial_active;
        let toggle_response = app
            .clone()
            .oneshot(
                admin_request(&detail_path)
                    .method(Method::PATCH)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        json!({
                            "is_active": toggled_active,
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(toggle_response.status(), StatusCode::OK);
        let toggled = json_body(toggle_response).await;
        assert_eq!(toggled["data"]["is_active"], toggled_active);

        // Toggle back
        let restore_response = app
            .clone()
            .oneshot(
                admin_request(&detail_path)
                    .method(Method::PATCH)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        json!({
                            "is_active": initial_active,
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(restore_response.status(), StatusCode::OK);
        let restored = json_body(restore_response).await;
        assert_eq!(restored["data"]["is_active"], initial_active);
    }

    db.cleanup().await;
}

/// Builds a project create body whose block `data` nests
/// `$serde_json::private::RawValue` payloads (RUSTSEC-2026-0650).
/// Depth 100 is about 127 KB, well under axum's default 2 MB body limit.
fn nested_raw_value_project_body(layers: usize) -> String {
    let mut nested = "1".to_string();
    for _ in 0..layers {
        let text = format!("{}{nested}{}", "[".repeat(120), "]".repeat(120))
            .replace('\\', "\\u005c")
            .replace('"', "\\u0022");
        nested = format!(r#"{{"$serde_json::private::RawValue":"{text}"}}"#);
    }
    format!(
        r#"{{"name":"Raw value probe","description":{{"schema":"acme:project/description@1","blocks":[{{"id":"project_raw_value_01","type":"notes.text","version":"initial","data":{nested}}}]}}}}"#
    )
}

#[tokio::test]
#[ignore = "requires disposable Postgres; run effigy dev:test"]
async fn nested_raw_value_project_description_gets_an_ordinary_error() {
    let db = setup_test_db().await;
    let (app, _admin_id) = admin_app(&db).await;
    let body = nested_raw_value_project_body(100);
    assert!(
        body.len() < 2 * 1024 * 1024,
        "payload must fit the body limit"
    );

    let response = app
        .clone()
        .oneshot(
            admin_request("/v1/admin/projects")
                .method(Method::POST)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("route response body should be readable");
    // Clean up before asserting so a failure does not leak the test database.
    db.cleanup().await;
    assert!(
        status.is_client_error(),
        "expected a client error, got {status}: {}",
        String::from_utf8_lossy(&bytes)
    );
}
