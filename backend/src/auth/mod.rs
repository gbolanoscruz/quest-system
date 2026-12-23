use argon2::{
    Argon2, PasswordHash, PasswordHasher, PasswordVerifier,
    password_hash::{SaltString, rand_core::OsRng},
};
use axum::{
    Json, Router,
    extract::{FromRequestParts, State},
    http::{StatusCode, header, request::Parts},
    routing::{get, post},
};
use jsonwebtoken::{DecodingKey, EncodingKey, Header, Validation, decode, encode};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::{AppState, error::ApiError};

mod crypto;

const TOKEN_TTL_SECONDS: u64 = 60 * 60 * 24; // 24 horas

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/auth/register", post(register_handler))
        .route("/api/auth/login", post(login_handler))
        .route("/api/auth/me", get(me_handler))
}

#[derive(Debug, Clone)]
pub struct AuthUser {
    pub user_id: Uuid,
    pub email: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct Claims {
    sub: String,
    email: String,
    iat: u64,
    exp: u64,
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let auth_header = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .ok_or_else(|| ApiError::Unauthorized("missing Authorization header".to_string()))?;

        let token = auth_header
            .strip_prefix("Bearer ")
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .ok_or_else(|| ApiError::Unauthorized("invalid Bearer token format".to_string()))?;

        crypto::install_provider()?;
        let decoding_key = DecodingKey::from_secret(state.jwt_secret.as_bytes())
            .map_err(|err| ApiError::Internal(format!("invalid jwt secret: {err}")))?;

        let token_data = decode::<Claims>(token, &decoding_key, &Validation::default())
            .map_err(|_| ApiError::Unauthorized("invalid or expired token".to_string()))?;

        let user_id = Uuid::parse_str(&token_data.claims.sub)
            .map_err(|_| ApiError::Unauthorized("invalid token subject".to_string()))?;

        Ok(Self {
            user_id,
            email: token_data.claims.email,
        })
    }
}

#[derive(Debug, Deserialize)]
pub struct RegisterRequest {
    pub email: String,
    pub display_name: String,
    pub password: String,
    pub timezone: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Serialize)]
pub struct UserResponse {
    pub id: Uuid,
    pub email: String,
    pub display_name: String,
    pub timezone: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Serialize)]
pub struct AuthResponse {
    pub access_token: String,
    pub token_type: &'static str,
    pub expires_in: u64,
    pub user: UserResponse,
}

#[derive(Debug, FromRow)]
struct UserRow {
    id: Uuid,
    email: String,
    display_name: String,
    password_hash: String,
    timezone: String,
    created_at: OffsetDateTime,
}

impl From<UserRow> for UserResponse {
    fn from(row: UserRow) -> Self {
        Self {
            id: row.id,
            email: row.email,
            display_name: row.display_name,
            timezone: row.timezone,
            created_at: row.created_at,
        }
    }
}

async fn register_handler(
    State(state): State<AppState>,
    Json(payload): Json<RegisterRequest>,
) -> Result<(StatusCode, Json<AuthResponse>), ApiError> {
    let pool = state.require_db()?;

    let email = payload.email.trim().to_lowercase();
    let display_name = payload.display_name.trim().to_string();
    let timezone = payload
        .timezone
        .as_deref()
        .map(str::trim)
        .filter(|tz| !tz.is_empty())
        .unwrap_or("America/Costa_Rica")
        .to_string();

    if !email.contains('@') || email.len() < 5 || email.len() > 255 {
        return Err(ApiError::BadRequest("invalid email address".to_string()));
    }
    if display_name.is_empty() || display_name.len() > 120 {
        return Err(ApiError::BadRequest(
            "display_name must be between 1 and 120 characters".to_string(),
        ));
    }
    if payload.password.len() < 8 || payload.password.len() > 128 {
        return Err(ApiError::BadRequest(
            "password must be between 8 and 128 characters".to_string(),
        ));
    }

    let password_hash = hash_password(payload.password).await?;

    let insert_result = sqlx::query_as::<_, UserRow>(
        "INSERT INTO users (email, display_name, password_hash, timezone)
         VALUES ($1, $2, $3, $4)
         RETURNING id, email, display_name, password_hash, timezone, created_at",
    )
    .bind(&email)
    .bind(&display_name)
    .bind(&password_hash)
    .bind(&timezone)
    .fetch_one(pool)
    .await;

    let user = match insert_result {
        Ok(row) => row,
        Err(sqlx::Error::Database(db_err)) if db_err.code().as_deref() == Some("23505") => {
            return Err(ApiError::Conflict(
                "email is already registered".to_string(),
            ));
        }
        Err(err) => return Err(ApiError::Internal(err.to_string())),
    };

    let access_token = issue_token(user.id, &user.email, &state.jwt_secret)?;

    Ok((
        StatusCode::CREATED,
        Json(AuthResponse {
            access_token,
            token_type: "Bearer",
            expires_in: TOKEN_TTL_SECONDS,
            user: user.into(),
        }),
    ))
}

async fn login_handler(
    State(state): State<AppState>,
    Json(payload): Json<LoginRequest>,
) -> Result<Json<AuthResponse>, ApiError> {
    let pool = state.require_db()?;
    let email = payload.email.trim().to_lowercase();

    let user = sqlx::query_as::<_, UserRow>(
        "SELECT id, email, display_name, password_hash, timezone, created_at
         FROM users
         WHERE email = $1",
    )
    .bind(&email)
    .fetch_optional(pool)
    .await
    .map_err(|err| ApiError::Internal(err.to_string()))?
    .ok_or_else(|| ApiError::Unauthorized("invalid email or password".to_string()))?;

    let valid = verify_password(payload.password, user.password_hash.clone()).await?;
    if !valid {
        return Err(ApiError::Unauthorized(
            "invalid email or password".to_string(),
        ));
    }

    let access_token = issue_token(user.id, &user.email, &state.jwt_secret)?;

    Ok(Json(AuthResponse {
        access_token,
        token_type: "Bearer",
        expires_in: TOKEN_TTL_SECONDS,
        user: user.into(),
    }))
}

async fn me_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
) -> Result<Json<UserResponse>, ApiError> {
    let pool = state.require_db()?;

    let user = sqlx::query_as::<_, UserRow>(
        "SELECT id, email, display_name, password_hash, timezone, created_at
         FROM users
         WHERE id = $1",
    )
    .bind(auth_user.user_id)
    .fetch_optional(pool)
    .await
    .map_err(|err| ApiError::Internal(err.to_string()))?
    .ok_or_else(|| ApiError::Unauthorized("user account not found".to_string()))?;

    Ok(Json(user.into()))
}

async fn hash_password(password: String) -> Result<String, ApiError> {
    tokio::task::spawn_blocking(move || {
        let salt = SaltString::generate(&mut OsRng);
        Argon2::default()
            .hash_password(password.as_bytes(), &salt)
            .map(|hash| hash.to_string())
            .map_err(|err| ApiError::Internal(format!("password hashing failed: {err}")))
    })
    .await
    .map_err(|err| ApiError::Internal(format!("hashing task failed: {err}")))?
}

async fn verify_password(password: String, password_hash: String) -> Result<bool, ApiError> {
    tokio::task::spawn_blocking(move || {
        let parsed = PasswordHash::new(&password_hash)
            .map_err(|err| ApiError::Internal(format!("invalid stored password hash: {err}")))?;

        Ok(Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok())
    })
    .await
    .map_err(|err| ApiError::Internal(format!("verify task failed: {err}")))?
}

fn issue_token(user_id: Uuid, email: &str, secret: &str) -> Result<String, ApiError> {
    crypto::install_provider()?;
    let now = u64::try_from(OffsetDateTime::now_utc().unix_timestamp()).unwrap_or(0);
    let claims = Claims {
        sub: user_id.to_string(),
        email: email.to_string(),
        iat: now,
        exp: now + TOKEN_TTL_SECONDS,
    };

    let encoding_key = EncodingKey::from_secret(secret.as_bytes())
        .map_err(|err| ApiError::Internal(format!("invalid jwt secret: {err}")))?;

    encode(&Header::default(), &claims, &encoding_key)
        .map_err(|err| ApiError::Internal(format!("jwt encoding failed: {err}")))
}
