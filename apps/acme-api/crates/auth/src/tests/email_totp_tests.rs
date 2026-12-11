use super::*;
use acme_db::auth::reserve_email_totp_send;

#[test]
fn test_generate_code_format() {
    for _ in 0..100 {
        let code = generate_code();
        assert_eq!(code.len(), 6);
        assert!(code.chars().all(|c| c.is_ascii_digit()));
    }
}

#[test]
fn test_generate_code_randomness() {
    // Generate multiple codes and ensure they're not all the same
    let codes: Vec<String> = (0..10).map(|_| generate_code()).collect();
    let unique: std::collections::HashSet<_> = codes.iter().collect();
    // With 10 codes from 1M possibilities, we should have high diversity
    assert!(unique.len() > 5);
}

#[test]
fn test_email_totp_config_defaults() {
    let config = EmailTotpConfig::default();
    assert_eq!(config.code_expiry_minutes, 10);
    assert_eq!(config.max_codes_per_hour, 5);
    assert_eq!(config.max_attempts, 5);
    assert_eq!(config.session_expiry_minutes, 5);
}

#[tokio::test]
#[ignore = "requires disposable Postgres; run effigy dev:test"]
async fn reserve_email_totp_send_grants_up_to_cap_then_refuses() {
    let db = acme_test_utils::setup_test_db().await;
    let pool = db.pool_clone();
    let user = acme_test_utils::fixtures::create_test_user(
        db.pool(),
        acme_test_utils::fixtures::CreateUserOptions::default(),
    )
    .await;

    for _ in 0..3 {
        assert!(reserve_email_totp_send(&pool, user.id, 3)
            .await
            .expect("reserve under cap"));
    }
    assert!(!reserve_email_totp_send(&pool, user.id, 3)
        .await
        .expect("reserve at cap"));

    let send_count: i32 = sqlx::query_scalar(
        "SELECT send_count FROM auth.email_totp_rate_limits \
         WHERE user_id = $1 AND hour_bucket = date_trunc('hour', NOW())",
    )
    .bind(user.id)
    .fetch_one(&pool)
    .await
    .expect("read send_count");
    assert_eq!(
        send_count, 3,
        "a refused reservation must not bump send_count"
    );
}

#[tokio::test]
#[ignore = "requires disposable Postgres; run effigy dev:test"]
async fn reserve_email_totp_send_refuses_zero_cap() {
    let db = acme_test_utils::setup_test_db().await;
    let pool = db.pool_clone();
    let user = acme_test_utils::fixtures::create_test_user(
        db.pool(),
        acme_test_utils::fixtures::CreateUserOptions::default(),
    )
    .await;

    assert!(!reserve_email_totp_send(&pool, user.id, 0)
        .await
        .expect("zero cap"));
}
