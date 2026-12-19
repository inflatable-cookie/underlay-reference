//! Passkey sign-in limits are per client, on the same resolved IP as the other
//! anonymous auth limits.

use std::net::SocketAddr;

use acme_test_utils::{setup_test_db, test_config};
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Request, StatusCode};
use axum::routing::post;
use axum::Router;
use tower::util::ServiceExt;
use underlay_http::TrustedProxyConfig;

use super::passkey_login_start;
use crate::routes::admin::jobs::tests::build_test_state;

const PATH: &str = "/v1/auth/passkeys/login/start";

/// Start a sign-in from a socket peer, claiming `forwarded` in a header that
/// no declared proxy vouches for.
async fn start(router: &Router, peer: &str, forwarded: &str, body: &str) -> StatusCode {
    let mut request = Request::builder()
        .method("POST")
        .uri(PATH)
        .header(header::CONTENT_TYPE, "application/json")
        .header("x-forwarded-for", forwarded)
        .body(Body::from(body.to_string()))
        .unwrap();
    request.extensions_mut().insert(ConnectInfo(
        format!("{peer}:54321").parse::<SocketAddr>().unwrap(),
    ));
    router.clone().oneshot(request).await.unwrap().status()
}

#[tokio::test]
#[ignore = "requires disposable Postgres; run effigy dev:test"]
async fn one_client_cannot_use_up_another_clients_passkey_sign_in_limit() {
    let db = setup_test_db().await;
    let router = Router::new()
        .route(PATH, post(passkey_login_start))
        .with_state(build_test_state(db.pool_clone()).await)
        .layer(axum::Extension(TrustedProxyConfig::None));
    let limit = test_config().shared.auth.passkey_login_rate_limit_per_hour;

    // Without an email, then with one. An unknown account is refused, but the
    // attempt still counts.
    for (body, allowed) in [
        ("{}", StatusCode::OK),
        (
            r#"{"email":"someone@example.test"}"#,
            StatusCode::BAD_REQUEST,
        ),
    ] {
        for attempt in 0..limit {
            let spoofed = format!("203.0.113.{attempt}");
            assert_eq!(
                start(&router, "198.51.100.7", &spoofed, body).await,
                allowed,
                "attempt {attempt} for {body}"
            );
        }
        assert_eq!(
            start(&router, "198.51.100.7", "203.0.113.200", body).await,
            StatusCode::TOO_MANY_REQUESTS,
            "a changed forwarding header must not reset the limit for {body}"
        );
        assert_eq!(
            start(&router, "198.51.100.8", "198.51.100.7", body).await,
            allowed,
            "another client was blocked for {body}"
        );
    }

    db.cleanup().await;
}
