use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use http_body_util::BodyExt;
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
