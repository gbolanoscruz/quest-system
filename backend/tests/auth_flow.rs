use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use http_body_util::BodyExt;
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode, errors::ErrorKind};
use quest_system_backend::{AppState, build_router, run_migrations};
use serde_json::{Value, json};
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt;
use uuid::Uuid;

const TEST_SECRET: &str = "quest-system-integration-test-secret-32chars";

#[tokio::test]
async fn me_rejects_missing_and_invalid_tokens() {
    let app = build_router(AppState {
        db: None,
        jwt_secret: TEST_SECRET.to_string(),
    });

    let res_missing = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/auth/me")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_missing.status(), StatusCode::UNAUTHORIZED);

    let res_invalid = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/auth/me")
                .header(header::AUTHORIZATION, "Bearer not.a.valid.jwt")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_invalid.status(), StatusCode::UNAUTHORIZED);

    let res_invalid_scheme = app
        .oneshot(
            Request::builder()
                .uri("/api/auth/me")
                .header(header::AUTHORIZATION, "Basic credentials")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_invalid_scheme.status(), StatusCode::UNAUTHORIZED);

    let unsupported_algorithm_error = encode(
        &Header::new(Algorithm::RS256),
        &json!({"sub": "not-a-user"}),
        &EncodingKey::from_secret(TEST_SECRET.as_bytes()).unwrap(),
    )
    .unwrap_err();
    assert_eq!(
        unsupported_algorithm_error.kind(),
        &ErrorKind::InvalidAlgorithm
    );
}

#[tokio::test]
async fn register_returns_service_unavailable_without_database() {
    let app = build_router(AppState {
        db: None,
        jwt_secret: TEST_SECRET.to_string(),
    });
    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/register")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "email": "hero@questsystem.dev",
                        "display_name": "Hero",
                        "password": "valid-password"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn register_login_and_me_flow_with_postgres() {
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("Skipping Postgres auth flow test: DATABASE_URL not set");
        return;
    };

    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&database_url)
        .await
        .expect("failed to connect to test Postgres");

    run_migrations(&pool)
        .await
        .expect("migrations should succeed");

    let app = build_router(AppState {
        db: Some(pool),
        jwt_secret: TEST_SECRET.to_string(),
    });

    let unique_email = format!("hero-{}@questsystem.dev", Uuid::new_v4());

    for invalid_payload in [
        json!({
            "email": "invalid",
            "display_name": "Hero",
            "password": "valid-password"
        }),
        json!({
            "email": format!("empty-name-{}@questsystem.dev", Uuid::new_v4()),
            "display_name": " ",
            "password": "valid-password"
        }),
        json!({
            "email": format!("long-name-{}@questsystem.dev", Uuid::new_v4()),
            "display_name": "a".repeat(121),
            "password": "valid-password"
        }),
        json!({
            "email": format!("short-password-{}@questsystem.dev", Uuid::new_v4()),
            "display_name": "Hero",
            "password": "short"
        }),
        json!({
            "email": format!("long-password-{}@questsystem.dev", Uuid::new_v4()),
            "display_name": "Hero",
            "password": "a".repeat(129)
        }),
    ] {
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/auth/register")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(invalid_payload.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    // 1. Register -> 201 Created
    let register_req = Request::builder()
        .method("POST")
        .uri("/api/auth/register")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({
                "email": unique_email,
                "display_name": "Alejandro",
                "password": "SuperSecretPassword123!"
            })
            .to_string(),
        ))
        .unwrap();

    let register_res = app.clone().oneshot(register_req).await.unwrap();
    assert_eq!(register_res.status(), StatusCode::CREATED);

    // 2. Duplicate email -> 409 Conflict
    let dup_req = Request::builder()
        .method("POST")
        .uri("/api/auth/register")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({
                "email": unique_email,
                "display_name": "Alejandro",
                "password": "SuperSecretPassword123!"
            })
            .to_string(),
        ))
        .unwrap();

    let dup_res = app.clone().oneshot(dup_req).await.unwrap();
    assert_eq!(dup_res.status(), StatusCode::CONFLICT);

    // 3. Wrong password -> 401 Unauthorized
    let bad_login_req = Request::builder()
        .method("POST")
        .uri("/api/auth/login")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({
                "email": unique_email,
                "password": "WrongPassword123!"
            })
            .to_string(),
        ))
        .unwrap();

    let bad_login_res = app.clone().oneshot(bad_login_req).await.unwrap();
    assert_eq!(bad_login_res.status(), StatusCode::UNAUTHORIZED);

    // 4. Valid login -> 200 OK + JWT
    let login_req = Request::builder()
        .method("POST")
        .uri("/api/auth/login")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({
                "email": unique_email,
                "password": "SuperSecretPassword123!"
            })
            .to_string(),
        ))
        .unwrap();

    let login_res = app.clone().oneshot(login_req).await.unwrap();
    assert_eq!(login_res.status(), StatusCode::OK);

    let login_body = login_res.into_body().collect().await.unwrap().to_bytes();
    let login_json: Value = serde_json::from_slice(&login_body).unwrap();
    let token = login_json["access_token"].as_str().unwrap();
    let created_at = login_json["user"]["created_at"].as_str().unwrap();
    assert!(
        time::OffsetDateTime::parse(created_at, &time::format_description::well_known::Rfc3339)
            .is_ok()
    );

    // 5. GET /api/auth/me with Bearer token -> 200 OK
    let me_req = Request::builder()
        .uri("/api/auth/me")
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .body(Body::empty())
        .unwrap();

    let me_res = app.oneshot(me_req).await.unwrap();
    assert_eq!(me_res.status(), StatusCode::OK);

    let me_body = me_res.into_body().collect().await.unwrap().to_bytes();
    let me_json: Value = serde_json::from_slice(&me_body).unwrap();
    assert_eq!(me_json["email"], unique_email);
    assert_eq!(me_json["display_name"], "Alejandro");
}
