//! DB-backed hardening tests for the local auth service (g01.008).
//!
//! These tests exercise the foundation-aligned refresh-replay revocation and
//! per-user 2FA throttling. They require a test database and are ignored by
//! the default suite; `effigy dev:test` runs them against disposable Postgres.

use super::*;

const TEST_PASSWORD: &str = "Str0ng!Passw0rd!42";

async fn test_service() -> (AcmeLocalAuthService, sqlx::PgPool, acme_test_utils::TestDb) {
    let db = acme_test_utils::setup_test_db().await;
    let pool = db.pool_clone();
    let service = AcmeLocalAuthService::from_config(pool.clone(), acme_test_utils::test_config())
        .expect("build auth service");
    (service, pool, db)
}

fn unique_email(prefix: &str) -> String {
    format!("{}-{}@example.test", prefix, Uuid::new_v7())
}

#[tokio::test]
#[ignore = "requires disposable Postgres; run effigy dev:test"]
async fn refresh_replay_revokes_session_family() {
    let (service, _pool, db) = test_service().await;

    let email = unique_email("replay");
    let session = service
        .register(&email, TEST_PASSWORD, "Replay Test")
        .await
        .expect("register");

    let first_token = session.refresh_token.clone();

    let refreshed = service.refresh(&first_token).await.expect("first refresh");
    let current_token = refreshed.refresh_token.clone();

    // Underlay 0.21.0 accepts the immediately previous refresh token inside
    // the replay window (10s default) and returns the current token.
    let window_replay = service
        .refresh(&first_token)
        .await
        .expect("previous token accepted inside replay window");
    assert_eq!(window_replay.refresh_token, current_token);

    // Rotate once more so first_token is older than one version.
    let rotated = service
        .refresh(&current_token)
        .await
        .expect("second refresh");
    let latest_token = rotated.refresh_token.clone();

    // Replaying a token older than one version must be rejected...
    let replay_err = service
        .refresh(&first_token)
        .await
        .expect_err("replayed superseded token must be rejected");
    assert!(
        matches!(
            replay_err,
            AuthError::TokenFingerprintMismatch | AuthError::TokenInvalid
        ),
        "unexpected replay error: {replay_err:?}"
    );

    // ...and must revoke the whole session family: the freshest token from
    // the legitimate rotation chain is now unusable too.
    let family_err = service
        .refresh(&latest_token)
        .await
        .expect_err("session family must be revoked after replay");
    assert!(
        matches!(family_err, AuthError::SessionRevoked),
        "unexpected post-replay error: {family_err:?}"
    );
    db.cleanup().await;
}

#[tokio::test]
#[ignore = "requires disposable Postgres; run effigy dev:test"]
async fn legitimate_refresh_chain_stays_valid() {
    let (service, _pool, db) = test_service().await;

    let email = unique_email("chain");
    let session = service
        .register(&email, TEST_PASSWORD, "Chain Test")
        .await
        .expect("register");

    // A well-behaved client rotating sequentially never trips reuse detection.
    let mut token = session.refresh_token.clone();
    for _ in 0..3 {
        let refreshed = service.refresh(&token).await.expect("sequential refresh");
        token = refreshed.refresh_token;
    }
    db.cleanup().await;
}

#[tokio::test]
#[ignore = "requires disposable Postgres; run effigy dev:test"]
async fn passkey_internal_credential_read_traverses_all_batches() {
    let (service, pool, db) = test_service().await;

    let registered = service
        .register(
            &unique_email("passkey-batch"),
            TEST_PASSWORD,
            "Passkey Batch Test",
        )
        .await
        .expect("register fixture user");
    let owner_id = registered.user.id.into_inner();
    let foreign_owner_id = uuid::Uuid::now_v7();
    sqlx::query("INSERT INTO auth.users (id, email) VALUES ($1, $2)")
        .bind(foreign_owner_id)
        .bind(unique_email("passkey-foreign"))
        .execute(&pool)
        .await
        .expect("insert foreign owner");

    let credential_ids = (0..205).map(|_| uuid::Uuid::now_v7()).collect::<Vec<_>>();
    let mut expected_ids = credential_ids
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>();
    expected_ids.sort();
    sqlx::query(
        r#"
        INSERT INTO auth.credentials (id, user_id, type, secret_encrypted, metadata, verified)
        SELECT id, $1, 'passkey',
               jsonb_build_object(
                   'credential_id', id::text,
                   'passkey_json', '{}',
                   'counter', NULL::text
               )::text,
               '{}'::jsonb, TRUE
        FROM UNNEST($2::uuid[]) AS credential_ids(id)
        "#,
    )
    .bind(owner_id)
    .bind(&credential_ids)
    .execute(&pool)
    .await
    .expect("insert passkey batch fixtures");

    let excluded_ids = [uuid::Uuid::now_v7(), uuid::Uuid::now_v7()];
    sqlx::query(
        r#"
        INSERT INTO auth.credentials (id, user_id, type, secret_encrypted, metadata, verified)
        SELECT id, user_id, 'passkey',
               jsonb_build_object(
                   'credential_id', id::text,
                   'passkey_json', '{}',
                   'counter', NULL::text
               )::text,
               '{}'::jsonb, verified
        FROM (VALUES ($1::uuid, $2::uuid, FALSE), ($3::uuid, $4::uuid, TRUE))
             AS excluded(id, user_id, verified)
        "#,
    )
    .bind(excluded_ids[0])
    .bind(owner_id)
    .bind(excluded_ids[1])
    .bind(foreign_owner_id)
    .execute(&pool)
    .await
    .expect("insert excluded passkey fixtures");

    let passkeys = service
        .find_passkey_credentials(registered.user.id)
        .await
        .expect("internal passkey read should traverse every batch");
    let actual_ids = passkeys
        .into_iter()
        .map(|passkey| passkey.credential_id)
        .collect::<Vec<_>>();
    assert_eq!(actual_ids, expected_ids);

    sqlx::query("DELETE FROM auth.users WHERE id = $1 OR id = $2")
        .bind(owner_id)
        .bind(foreign_owner_id)
        .execute(&pool)
        .await
        .expect("cleanup passkey batch fixtures");
    db.cleanup().await;
}

#[tokio::test]
#[ignore = "requires disposable Postgres; run effigy dev:test"]
async fn totp_verification_is_throttled_per_user() {
    let (service, pool, db) = test_service().await;

    let email = unique_email("throttle");
    let session = service
        .register(&email, TEST_PASSWORD, "Throttle Test")
        .await
        .expect("register");
    let user_id = session.user.id;

    // Install a TOTP credential directly; without ENCRYPTION_KEY the secret
    // is stored as plaintext base32, which the service accepts in dev/test.
    let credential_id = Uuid::new_v7();
    sqlx::query(
        r#"
        INSERT INTO auth.credentials (
            id, user_id, type, secret_encrypted, metadata, verified,
            created_at, updated_at
        ) VALUES ($1, $2, 'totp', $3, $4, TRUE, NOW(), NOW())
        "#,
    )
    .bind(credential_id.into_inner())
    .bind(user_id.into_inner())
    .bind("JBSWY3DPEHPK3PXP")
    .bind(serde_json::json!({}))
    .execute(&pool)
    .await
    .expect("insert totp credential");

    sqlx::query(
        r#"
        INSERT INTO auth.totp_credential (credential_id, last_counter, backup_code_hashes)
        VALUES ($1, 0, '[]'::jsonb)
        "#,
    )
    .bind(credential_id.into_inner())
    .execute(&pool)
    .await
    .expect("insert totp rotation row");

    // Default per-user 2FA budget is max_totp_attempts (5). Wrong codes must
    // start returning RateLimited before exhausting the outer login limit.
    let mut rate_limited = false;
    for _ in 0..6 {
        match service
            .login_with_password_and_ip(&email, TEST_PASSWORD, Some("000000"), None)
            .await
        {
            Err(AuthError::RateLimited { .. }) => {
                rate_limited = true;
                break;
            }
            Err(_) => {}
            Ok(_) => panic!("wrong TOTP code was accepted"),
        }
    }

    assert!(
        rate_limited,
        "2FA verification was never rate limited after repeated wrong codes"
    );

    // The throttle is per-user: an unrelated user still verifies normally
    // (i.e. fails with a non-rate-limit error on a wrong code).
    let other_email = unique_email("throttle-other");
    let other = service
        .register(&other_email, TEST_PASSWORD, "Throttle Other")
        .await
        .expect("register other");

    let other_credential_id = Uuid::new_v7();
    sqlx::query(
        r#"
        INSERT INTO auth.credentials (
            id, user_id, type, secret_encrypted, metadata, verified,
            created_at, updated_at
        ) VALUES ($1, $2, 'totp', $3, $4, TRUE, NOW(), NOW())
        "#,
    )
    .bind(other_credential_id.into_inner())
    .bind(other.user.id.into_inner())
    .bind("JBSWY3DPEHPK3PXP")
    .bind(serde_json::json!({}))
    .execute(&pool)
    .await
    .expect("insert totp credential (other)");

    sqlx::query(
        r#"
        INSERT INTO auth.totp_credential (credential_id, last_counter, backup_code_hashes)
        VALUES ($1, 0, '[]'::jsonb)
        "#,
    )
    .bind(other_credential_id.into_inner())
    .execute(&pool)
    .await
    .expect("insert totp rotation row (other)");

    let err = service
        .login_with_password_and_ip(&other_email, TEST_PASSWORD, Some("000000"), None)
        .await
        .expect_err("wrong TOTP code must fail");
    assert!(
        !matches!(err, AuthError::RateLimited { .. }),
        "fresh user was rate limited by another user's 2FA attempts"
    );
    db.cleanup().await;
}

/// Insert a passkey row with the metadata `passkey_register_finish` saves.
async fn insert_passkey(
    pool: &sqlx::PgPool,
    user_id: Uuid,
    credential_id: &str,
) -> Result<sqlx::types::Uuid, sqlx::Error> {
    let stored = underlay_auth::webauthn::StoredPasskey {
        credential_id: credential_id.into(),
        passkey_json: "{}".into(),
        counter: None,
    };
    let metadata =
        underlay_auth::webauthn::WebAuthnService::credential_metadata_from_stored_passkey(&stored);
    let id = Uuid::new_v7().into_inner();
    sqlx::query(
        r#"
        INSERT INTO auth.credentials (id, user_id, type, secret_encrypted, metadata, verified)
        VALUES ($1, $2, 'passkey', $3, $4, TRUE)
        "#,
    )
    .bind(id)
    .bind(user_id.into_inner())
    .bind(serde_json::to_string(&stored).expect("encode passkey"))
    .bind(serde_json::to_value(&metadata).expect("encode metadata"))
    .execute(pool)
    .await?;
    Ok(id)
}

#[tokio::test]
#[ignore = "requires disposable Postgres; run effigy dev:test"]
async fn saved_passkey_is_found_by_its_credential_id() {
    let (service, pool, db) = test_service().await;
    let user_id = service
        .register(&unique_email("passkey-find"), TEST_PASSWORD, "Passkey Find")
        .await
        .expect("register")
        .user
        .id;
    let id = insert_passkey(&pool, user_id, "saved-credential")
        .await
        .expect("insert passkey");

    let (found_user, found_id, stored) = service
        .find_passkey_by_credential_id("saved-credential")
        .await
        .expect("lookup")
        .expect("saved passkey is found");

    assert_eq!(found_user, user_id);
    assert_eq!(found_id.into_inner(), id);
    assert_eq!(stored.credential_id, "saved-credential");
    db.cleanup().await;
}

#[tokio::test]
#[ignore = "requires disposable Postgres; run effigy dev:test"]
async fn duplicate_passkey_credential_id_is_rejected() {
    let (service, pool, db) = test_service().await;
    let mut user_ids = Vec::new();
    for prefix in ["passkey-first", "passkey-second"] {
        let session = service
            .register(&unique_email(prefix), TEST_PASSWORD, "Passkey Unique")
            .await
            .expect("register");
        user_ids.push(session.user.id);
    }
    insert_passkey(&pool, user_ids[0], "shared-credential")
        .await
        .expect("first passkey");

    let err = insert_passkey(&pool, user_ids[1], "shared-credential")
        .await
        .expect_err("second passkey with the same credential ID must be rejected");

    assert_eq!(
        err.as_database_error().and_then(|e| e.constraint()),
        Some("idx_auth_passkey_credential_id_unique")
    );
    db.cleanup().await;
}

const CREDENTIAL_ID_MIGRATION: &str =
    include_str!("../../../../migrations/202612190000__passkey_credential_id_key.sql");

/// Run the credential ID migration in one transaction, as the migrator does.
async fn run_credential_id_migration(pool: &sqlx::PgPool) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::raw_sql(CREDENTIAL_ID_MIGRATION)
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}

#[tokio::test]
#[ignore = "requires disposable Postgres; run effigy dev:test"]
async fn credential_id_migration_renames_old_keys_and_stops_on_duplicates() {
    let (service, pool, db) = test_service().await;
    let user_id = service
        .register(
            &unique_email("passkey-migrate"),
            TEST_PASSWORD,
            "Passkey Migrate",
        )
        .await
        .expect("register")
        .user
        .id;

    // The index is already correct here, and the migration must accept that.
    run_credential_id_migration(&pool)
        .await
        .expect("rerun over a correct index");

    // Return to the baseline index with two rows under the old key.
    sqlx::raw_sql(
        r#"
        DROP INDEX auth.idx_auth_passkey_credential_id_unique;
        CREATE UNIQUE INDEX idx_auth_passkey_credential_id_unique
            ON auth.credentials ((metadata->>'credentialId'))
            WHERE type = 'passkey';
        "#,
    )
    .execute(&pool)
    .await
    .expect("restore baseline index");
    let first = insert_passkey(&pool, user_id, "old-credential")
        .await
        .expect("first passkey");
    let second = insert_passkey(&pool, user_id, "other-credential")
        .await
        .expect("second passkey");
    let old_key = |id: sqlx::types::Uuid, credential_id: &'static str| {
        sqlx::query("UPDATE auth.credentials SET metadata = $2 WHERE id = $1")
            .bind(id)
            .bind(serde_json::json!({ "type": "passkey", "credentialId": credential_id }))
    };
    old_key(first, "old-credential")
        .execute(&pool)
        .await
        .expect("use old key");
    // Same ID under the new key: only detectable once the old key is renamed.
    sqlx::query(
        "UPDATE auth.credentials SET metadata = jsonb_set(metadata, '{credential_id}', '\"old-credential\"') WHERE id = $1",
    )
    .bind(second)
    .execute(&pool)
    .await
    .expect("duplicate the credential ID");

    let err = run_credential_id_migration(&pool)
        .await
        .expect_err("duplicates must stop the migration");
    assert!(
        err.to_string()
            .contains("duplicate passkey credential IDs: 1"),
        "unexpected error: {err}"
    );
    let untouched: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM auth.credentials WHERE type = 'passkey' AND (id = $1 AND metadata ? 'credentialId' OR id = $2)",
    )
    .bind(first)
    .bind(second)
    .fetch_one(&pool)
    .await
    .expect("count passkeys");
    assert_eq!(
        untouched, 2,
        "a stopped migration changes and deletes nothing"
    );

    sqlx::query("DELETE FROM auth.credentials WHERE id = $1")
        .bind(second)
        .execute(&pool)
        .await
        .expect("resolve the duplicate");
    run_credential_id_migration(&pool)
        .await
        .expect("migrate old keys");

    let (_, found_id, _) = service
        .find_passkey_by_credential_id("old-credential")
        .await
        .expect("lookup")
        .expect("renamed passkey is found");
    assert_eq!(found_id.into_inner(), first);
    db.cleanup().await;
}

const METADATA_KEY_MIGRATION: &str =
    include_str!("../../../../migrations/202612190100__credential_metadata_keys.sql");

#[tokio::test]
#[ignore = "requires disposable Postgres; run effigy dev:test"]
async fn metadata_key_migration_renames_the_remaining_old_keys() {
    let (service, pool, db) = test_service().await;
    let user_id = service
        .register(
            &unique_email("metadata-keys"),
            TEST_PASSWORD,
            "Metadata Keys",
        )
        .await
        .expect("register")
        .user
        .id
        .into_inner();

    sqlx::query(
        "UPDATE auth.credentials SET metadata = $2 WHERE user_id = $1 AND type = 'password'",
    )
    .bind(user_id)
    .bind(serde_json::json!({ "type": "password", "memoryKb": 65536 }))
    .execute(&pool)
    .await
    .expect("old password key");
    sqlx::query(
        r#"
        INSERT INTO auth.credentials (id, user_id, type, secret_encrypted, metadata)
        VALUES ($1, $2, 'totp', '', '{"lastCounter": 7}'),
               ($3, $2, 'oauth_google', '', '{"googleUserId": "old", "google_user_id": "new"}')
        "#,
    )
    .bind(Uuid::new_v7().into_inner())
    .bind(user_id)
    .bind(Uuid::new_v7().into_inner())
    .execute(&pool)
    .await
    .expect("other old keys");

    sqlx::raw_sql(METADATA_KEY_MIGRATION)
        .execute(&pool)
        .await
        .expect("migrate old keys");

    let metadata: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT metadata FROM auth.credentials WHERE user_id = $1 ORDER BY type",
    )
    .bind(user_id)
    .fetch_all(&pool)
    .await
    .expect("read metadata");
    assert_eq!(
        metadata,
        [
            serde_json::json!({ "googleUserId": "old", "google_user_id": "new" }),
            serde_json::json!({ "type": "password", "memory_kb": 65536 }),
            serde_json::json!({ "last_counter": 7 }),
        ]
    );
    db.cleanup().await;
}

/// A registration response as an authenticator would send it, using "none"
/// attestation so nothing needs signing.
fn registration_credential(
    start: &underlay_auth::webauthn::StartPasskeyRegistrationResponse,
) -> RegisterPublicKeyCredential {
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use base64::Engine;

    // SHA-256 of the test relying party ID, `localhost`.
    const RP_ID_HASH: &str = "49960de5880e8c687434170f6476605b8fe4aeb9a28632c7995cf3ba831d9763";
    // The P-256 generator point: a public key that is valid on the curve.
    const KEY_X: &str = "6b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c296";
    const KEY_Y: &str = "4fe342e2fe1a7f9b8ee7eb4a7c0f9e162bce33576b315ececbb6406837bf51f5";

    fn hex(value: &str) -> Vec<u8> {
        (0..value.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&value[i..i + 2], 16).expect("hex"))
            .collect()
    }

    let id = uuid::Uuid::now_v7();

    let mut auth_data = hex(RP_ID_HASH);
    auth_data.push(0x45); // user present, user verified, credential attached
    auth_data.extend([0; 4]); // signature counter
    auth_data.extend([0; 16]); // AAGUID
    auth_data.extend([0, 16]); // credential ID length
    auth_data.extend(id.as_bytes());
    // COSE key: EC2, ES256, P-256, x, y.
    auth_data.extend([0xa5, 0x01, 0x02, 0x03, 0x26, 0x20, 0x01, 0x21, 0x58, 0x20]);
    auth_data.extend(hex(KEY_X));
    auth_data.extend([0x22, 0x58, 0x20]);
    auth_data.extend(hex(KEY_Y));

    // CBOR: {"fmt": "none", "attStmt": {}, "authData": <bytes>}
    let mut attestation = b"\xa3\x63fmt\x64none\x67attStmt\xa0\x68authData\x58".to_vec();
    attestation.push(u8::try_from(auth_data.len()).expect("short authData"));
    attestation.extend(auth_data);

    let options = serde_json::to_value(&start.options).expect("serialize options");
    let client_data = serde_json::json!({
        "type": "webauthn.create",
        "challenge": options["publicKey"]["challenge"],
        "origin": "http://localhost:3000",
    });

    let id = URL_SAFE_NO_PAD.encode(id.as_bytes());
    serde_json::from_value(serde_json::json!({
        "id": id,
        "rawId": id,
        "type": "public-key",
        "response": {
            "attestationObject": URL_SAFE_NO_PAD.encode(attestation),
            "clientDataJSON": URL_SAFE_NO_PAD.encode(client_data.to_string()),
        },
    }))
    .expect("registration credential")
}

#[tokio::test]
#[ignore = "requires disposable Postgres; run effigy dev:test"]
async fn passkey_registration_counts_once() {
    let (service, _pool, db) = test_service().await;

    let user_id = service
        .register(
            &unique_email("passkey-limit"),
            TEST_PASSWORD,
            "Passkey Limit Test",
        )
        .await
        .expect("register fixture user")
        .user
        .id;

    let mut used = None;
    for attempt in 0..service.config.passkey_register_rate_limit_per_hour {
        let start = service
            .passkey_register_start(user_id)
            .await
            .unwrap_or_else(|err| panic!("start {attempt}: {err:?}"));
        let state_id = Uuid::parse_str(&start.state_id).expect("state id");
        service
            .passkey_register_finish(user_id, state_id, registration_credential(&start), None)
            .await
            .unwrap_or_else(|err| panic!("finish {attempt}: {err:?}"));
        used = Some((state_id, start));
    }

    // Finish is not counted, so it rests on the state working only once.
    let (state_id, start) = used.expect("at least one registration");
    let replay = service
        .passkey_register_finish(user_id, state_id, registration_credential(&start), None)
        .await
        .expect_err("registration state must be single-use");
    assert!(
        matches!(replay, AuthError::BadRequest(_)),
        "unexpected replay error: {replay:?}"
    );

    let refused = service.passkey_register_start(user_id).await;
    assert!(
        matches!(refused, Err(AuthError::RateLimited { .. })),
        "start past the limit was not refused"
    );
    db.cleanup().await;
}

#[tokio::test]
#[ignore = "requires disposable Postgres; run effigy dev:test"]
async fn refresh_limits_isolate_sessions_and_bad_tokens() {
    let (service, _pool, db) = test_service().await;
    let first = service
        .register(&unique_email("limit-one"), TEST_PASSWORD, "One")
        .await
        .unwrap();
    let second = service
        .register(&unique_email("limit-two"), TEST_PASSWORD, "Two")
        .await
        .unwrap();
    let original = SessionFingerprint::new(Some("192.0.2.1".into()), Some("agent-one".into()));
    let changed = SessionFingerprint::new(Some("192.0.2.1".into()), Some("agent-two".into()));
    for _ in 0..service.config.refresh_rate_limit_per_hour {
        service
            .check_refresh_rate_limit(Some(&first.refresh_token), &original)
            .await
            .unwrap();
        service
            .check_refresh_rate_limit(Some("invalid"), &original)
            .await
            .unwrap();
    }
    assert!(matches!(
        service
            .check_refresh_rate_limit(Some(&first.refresh_token), &changed)
            .await,
        Err(AuthError::RateLimited { .. })
    ));
    assert!(matches!(
        service.check_refresh_rate_limit(None, &changed).await,
        Err(AuthError::RateLimited { .. })
    ));
    service
        .check_refresh_rate_limit(Some(&second.refresh_token), &changed)
        .await
        .unwrap();
    service
        .refresh(&first.refresh_token)
        .await
        .expect("limited session remains usable");
    db.cleanup().await;
}
