use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use http_body_util::BodyExt;
use quest_system_backend::{AppState, build_router, run_migrations};
use serde_json::{Value, json};
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt;
use uuid::Uuid;

const TEST_JWT_SECRET: &str = "test-secret-key-at-least-32-chars-long";

async fn send_json(
    app: &Router,
    method: Method,
    uri: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(t) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {t}"));
    }

    let request = match body {
        Some(payload) => builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(payload.to_string()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    };

    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let json = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };

    (status, json)
}

#[tokio::test]
async fn quests_endpoints_require_authentication() {
    let app = build_router(AppState {
        db: None,
        jwt_secret: TEST_JWT_SECRET.to_string(),
    });

    let (status, _) = send_json(&app, Method::GET, "/api/quests", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/quests",
        None,
        Some(json!({ "title": "Unauthorized quest" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn quests_crud_sequential_subquests_and_user_isolation_with_postgres() {
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("Skipping Postgres integration test: DATABASE_URL not set");
        return;
    };

    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&database_url)
        .await
        .expect("failed to connect to test Postgres");

    run_migrations(&pool)
        .await
        .expect("V1 migration should succeed");

    let app = build_router(AppState {
        db: Some(pool),
        jwt_secret: TEST_JWT_SECRET.to_string(),
    });

    // Register User A and User B
    let email_a = format!("hero-a-{}@example.com", Uuid::new_v4());
    let email_b = format!("hero-b-{}@example.com", Uuid::new_v4());

    let (status, user_a) = send_json(
        &app,
        Method::POST,
        "/api/auth/register",
        None,
        Some(json!({
            "email": email_a,
            "display_name": "Hero A",
            "password": "strongpassword123"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let token_a = user_a["access_token"].as_str().unwrap().to_string();

    let (status, user_b) = send_json(
        &app,
        Method::POST,
        "/api/auth/register",
        None,
        Some(json!({
            "email": email_b,
            "display_name": "Hero B",
            "password": "strongpassword123"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let token_b = user_b["access_token"].as_str().unwrap().to_string();

    // Empty list for a fresh user
    let (status, empty_list) =
        send_json(&app, Method::GET, "/api/quests", Some(&token_a), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(empty_list.as_array().unwrap().len(), 0);

    // Validation errors -> 400 Bad Request
    for invalid_payload in [
        json!({ "title": "   " }),
        json!({ "title": "Bad type", "quest_type": "EPIC" }),
        json!({ "title": "Bad status", "status": "UNKNOWN" }),
        json!({ "title": "Bad priority", "priority": 5 }),
        json!({ "title": "Bad estimate", "estimated_minutes": 0 }),
        json!({
            "title": "Bad dates",
            "start_at": "2026-12-20T18:00:00Z",
            "due_at": "2026-12-18T12:00:00Z"
        }),
        json!({
            "title": "Too many sub-quests",
            "sub_quests": (0..101).map(|i| json!({ "title": format!("Step {i}") })).collect::<Vec<_>>()
        }),
    ] {
        let (status, _) = send_json(
            &app,
            Method::POST,
            "/api/quests",
            Some(&token_a),
            Some(invalid_payload),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    let (status, _) = send_json(
        &app,
        Method::GET,
        "/api/quests?status=INVALID",
        Some(&token_a),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // User A creates a MAIN quest with 2 sequential sub-quests + 1 optional sub-quest
    let (status, created) = send_json(
        &app,
        Method::POST,
        "/api/quests",
        Some(&token_a),
        Some(json!({
            "title": "Launch Quest System MVP",
            "description": "Ship backend CRUD and tests",
            "quest_type": "MAIN",
            "priority": 1,
            "estimated_minutes": 90,
            "start_at": "2026-12-18T12:00:00Z",
            "due_at": "2026-12-20T18:00:00Z",
            "sub_quests": [
                { "title": "Step 1: Design API", "position": 0, "is_sequential": true },
                { "title": "Step 2: Implement handlers", "position": 1, "is_sequential": true },
                { "title": "Bonus: Add sample seed", "position": 2, "is_sequential": false }
            ]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(created["quest_type"], "MAIN");
    assert_eq!(created["priority"], 1);
    assert_eq!(created["progress"]["completed"], 0);
    assert_eq!(created["progress"]["total"], 3);
    assert!(
        time::OffsetDateTime::parse(
            created["created_at"].as_str().unwrap(),
            &time::format_description::well_known::Rfc3339,
        )
        .is_ok()
    );

    let quest_id = created["id"].as_str().unwrap();
    let sub_1_id = created["sub_quests"][0]["id"].as_str().unwrap();
    let sub_2_id = created["sub_quests"][1]["id"].as_str().unwrap();
    let sub_3_id = created["sub_quests"][2]["id"].as_str().unwrap();

    // User B cannot view or delete User A's quest
    let (status, _) = send_json(
        &app,
        Method::GET,
        &format!("/api/quests/{quest_id}"),
        Some(&token_b),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/quests/{quest_id}"),
        Some(&token_b),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Completing Step 2 before Step 1 fails with 409 Conflict
    let (status, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/quests/{quest_id}/sub-quests/{sub_2_id}"),
        Some(&token_a),
        Some(json!({ "is_completed": true })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Completing optional Step 3 out of order succeeds, and unchecking clears completed_at
    let (status, sub_3_updated) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/quests/{quest_id}/sub-quests/{sub_3_id}"),
        Some(&token_a),
        Some(json!({ "is_completed": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(sub_3_updated["is_completed"], true);

    let (status, sub_3_unchecked) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/quests/{quest_id}/sub-quests/{sub_3_id}"),
        Some(&token_a),
        Some(json!({ "is_completed": false })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(sub_3_unchecked["is_completed"], false);
    assert!(sub_3_unchecked["completed_at"].is_null());

    let (status, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/quests/{quest_id}/sub-quests/{sub_3_id}"),
        Some(&token_a),
        Some(json!({ "is_completed": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // Completing Step 1 then Step 2 succeeds
    let (status, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/quests/{quest_id}/sub-quests/{sub_1_id}"),
        Some(&token_a),
        Some(json!({ "is_completed": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/quests/{quest_id}/sub-quests/{sub_2_id}"),
        Some(&token_a),
        Some(json!({ "is_completed": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // Progress is now 3/3 (100%)
    let (status, fetched) = send_json(
        &app,
        Method::GET,
        &format!("/api/quests/{quest_id}"),
        Some(&token_a),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(fetched["progress"]["completed"], 3);
    assert_eq!(fetched["progress"]["total"], 3);
    assert_eq!(fetched["progress"]["percent"], 100);

    // Mark quest COMPLETED and verify filtering in GET /api/quests
    let (status, updated_quest) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/quests/{quest_id}"),
        Some(&token_a),
        Some(json!({
            "title": "Launch Quest System MVP v1",
            "status": "COMPLETED",
            "priority": 2,
            "estimated_minutes": 120
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated_quest["status"], "COMPLETED");
    assert!(updated_quest["completed_at"].is_string());

    let (status, list) = send_json(
        &app,
        Method::GET,
        "/api/quests?status=COMPLETED&quest_type=MAIN",
        Some(&token_a),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list.as_array().unwrap().len(), 1);

    // Missing sub-quest -> 404 Not Found
    let missing_sub_id = Uuid::new_v4();
    let (status, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/quests/{quest_id}/sub-quests/{missing_sub_id}"),
        Some(&token_a),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Add and delete an extra sub-quest, then delete the quest
    let (status, extra_sub) = send_json(
        &app,
        Method::POST,
        &format!("/api/quests/{quest_id}/sub-quests"),
        Some(&token_a),
        Some(json!({ "title": "Cleanup step" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let extra_sub_id = extra_sub["id"].as_str().unwrap();

    let (status, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/quests/{quest_id}/sub-quests/{extra_sub_id}"),
        Some(&token_a),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (status, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/quests/{quest_id}"),
        Some(&token_a),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}
