use axum::{http::StatusCode, response::IntoResponse};
use http_body_util::BodyExt;
use quest_system_backend::error::ApiError;

#[tokio::test]
async fn maps_errors_to_status_and_safe_messages() {
    let cases = [
        (
            ApiError::BadRequest("invalid input".to_string()),
            StatusCode::BAD_REQUEST,
            "invalid input",
        ),
        (
            ApiError::Unauthorized("not authorized".to_string()),
            StatusCode::UNAUTHORIZED,
            "not authorized",
        ),
        (
            ApiError::Conflict("conflict".to_string()),
            StatusCode::CONFLICT,
            "conflict",
        ),
        (
            ApiError::ServiceUnavailable("unavailable".to_string()),
            StatusCode::SERVICE_UNAVAILABLE,
            "unavailable",
        ),
        (
            ApiError::Internal("database details".to_string()),
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal server error",
        ),
        (
            ApiError::NotFound("not found".to_string()),
            StatusCode::NOT_FOUND,
            "not found",
        ),
    ];

    for (error, expected_status, expected_message) in cases {
        let response = error.into_response();
        assert_eq!(response.status(), expected_status);

        let body = response.into_body().collect().await.unwrap().to_bytes();
        let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["error"], expected_message);
    }
}
