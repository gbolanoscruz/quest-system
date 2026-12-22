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
async fn entities_endpoints_require_authentication() {
    let app = build_router(AppState {
        db: None,
        jwt_secret: TEST_JWT_SECRET.to_string(),
    });

    let (status, _) = send_json(&app, Method::GET, "/api/entities", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/entities",
        None,
        Some(json!({ "name": "Milo", "entity_type": "PET" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn entities_crud_quest_tagging_and_user_isolation_with_postgres() {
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
    let email_a = format!("entity-a-{}@example.com", Uuid::new_v4());
    let email_b = format!("entity-b-{}@example.com", Uuid::new_v4());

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

    // Validation errors -> 400 Bad Request
    for invalid in [
        json!({ "name": "  ", "entity_type": "PET" }),
        json!({ "name": "a".repeat(121), "entity_type": "PET" }),
        json!({ "name": "Milo", "entity_type": "DRAGON" }),
    ] {
        let (status, _) = send_json(
            &app,
            Method::POST,
            "/api/entities",
            Some(&token_a),
            Some(invalid),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    let (status, _) = send_json(
        &app,
        Method::GET,
        "/api/entities?entity_type=INVALID",
        Some(&token_a),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Create two entities for User A
    let (status, pet) = send_json(
        &app,
        Method::POST,
        "/api/entities",
        Some(&token_a),
        Some(json!({
            "name": "Milo",
            "entity_type": "pet",
            "notes": "Golden retriever"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(pet["entity_type"], "PET");
    let pet_id = pet["id"].as_str().unwrap();

    // Duplicate (user_id, name, entity_type) -> 409 Conflict
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/entities",
        Some(&token_a),
        Some(json!({ "name": "Milo", "entity_type": "PET" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    let (status, place) = send_json(
        &app,
        Method::POST,
        "/api/entities",
        Some(&token_a),
        Some(json!({ "name": "Vet Clinic", "entity_type": "PLACE" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let place_id = place["id"].as_str().unwrap();

    // List & filter by entity_type
    let (status, pets_only) = send_json(
        &app,
        Method::GET,
        "/api/entities?entity_type=PET",
        Some(&token_a),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(pets_only.as_array().unwrap().len(), 1);

    // Get & update entity
    let (status, fetched_pet) = send_json(
        &app,
        Method::GET,
        &format!("/api/entities/{pet_id}"),
        Some(&token_a),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(fetched_pet["name"], "Milo");

    let (status, updated_pet) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/entities/{pet_id}"),
        Some(&token_a),
        Some(json!({ "notes": "Annual vaccine due" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated_pet["notes"], "Annual vaccine due");

    // Duplicate on PATCH -> 409 Conflict
    let (status, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/entities/{place_id}"),
        Some(&token_a),
        Some(json!({ "name": "Milo", "entity_type": "PET" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // User A creates a quest and tags it with Milo (idempotent)
    let (status, quest) = send_json(
        &app,
        Method::POST,
        "/api/quests",
        Some(&token_a),
        Some(json!({ "title": "Take Milo to the vet", "quest_type": "SIDE" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let quest_id = quest["id"].as_str().unwrap();

    let (status, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/quests/{quest_id}/entities/{pet_id}"),
        Some(&token_a),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (status, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/quests/{quest_id}/entities/{pet_id}"),
        Some(&token_a),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    // GET /api/quests/{id} and GET /api/quests?entity_id=... return the tagged entity
    let (status, quest_detail) = send_json(
        &app,
        Method::GET,
        &format!("/api/quests/{quest_id}"),
        Some(&token_a),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(quest_detail["entities"].as_array().unwrap().len(), 1);
    assert_eq!(quest_detail["entities"][0]["name"], "Milo");

    let (status, filtered_quests) = send_json(
        &app,
        Method::GET,
        &format!("/api/quests?entity_id={pet_id}"),
        Some(&token_a),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(filtered_quests.as_array().unwrap().len(), 1);
    assert_eq!(filtered_quests[0]["id"], quest_id);

    // Cross-user isolation: User B cannot view, link, or delete User A's entity/quest
    let (status, _) = send_json(
        &app,
        Method::GET,
        &format!("/api/entities/{pet_id}"),
        Some(&token_b),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/quests/{quest_id}/entities/{pet_id}"),
        Some(&token_b),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/entities/{pet_id}"),
        Some(&token_b),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Unlink entity from quest (second unlink -> 404)
    let (status, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/quests/{quest_id}/entities/{pet_id}"),
        Some(&token_a),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (status, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/quests/{quest_id}/entities/{pet_id}"),
        Some(&token_a),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Delete entities -> 204 No Content
    let (status, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/entities/{pet_id}"),
        Some(&token_a),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (status, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/entities/{place_id}"),
        Some(&token_a),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}
