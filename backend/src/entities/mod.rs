use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::{AppState, auth::AuthUser, error::ApiError};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/entities", post(create_entity).get(list_entities))
        .route(
            "/api/entities/{id}",
            get(get_entity).patch(update_entity).delete(delete_entity),
        )
        .route(
            "/api/quests/{quest_id}/entities/{entity_id}",
            post(link_entity_to_quest).delete(unlink_entity_from_quest),
        )
}

#[derive(Debug, Deserialize)]
pub struct ListEntitiesQuery {
    pub entity_type: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateEntityRequest {
    pub name: String,
    pub entity_type: String,
    pub notes: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateEntityRequest {
    pub name: Option<String>,
    pub entity_type: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Serialize, FromRow)]
pub struct RelatedEntityResponse {
    pub id: Uuid,
    pub user_id: Uuid,
    pub name: String,
    pub entity_type: String,
    pub notes: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

async fn create_entity(
    State(state): State<AppState>,
    auth_user: AuthUser,
    Json(payload): Json<CreateEntityRequest>,
) -> Result<(StatusCode, Json<RelatedEntityResponse>), ApiError> {
    let pool = state.require_db()?;

    let name = validate_name(&payload.name)?;
    let entity_type = validate_entity_type(&payload.entity_type)?;
    let notes = clean_optional_text(payload.notes);

    let insert_result = sqlx::query_as::<_, RelatedEntityResponse>(
        "INSERT INTO related_entities (user_id, name, entity_type, notes)
         VALUES ($1, $2, $3, $4)
         RETURNING id, user_id, name, entity_type, notes, created_at, updated_at",
    )
    .bind(auth_user.user_id)
    .bind(&name)
    .bind(&entity_type)
    .bind(&notes)
    .fetch_one(pool)
    .await;

    let entity = match insert_result {
        Ok(row) => row,
        Err(sqlx::Error::Database(db_err)) if db_err.code().as_deref() == Some("23505") => {
            return Err(ApiError::Conflict(
                "an entity with that name and type already exists".to_string(),
            ));
        }
        Err(err) => return Err(ApiError::Internal(err.to_string())),
    };

    Ok((StatusCode::CREATED, Json(entity)))
}

async fn list_entities(
    State(state): State<AppState>,
    auth_user: AuthUser,
    Query(query): Query<ListEntitiesQuery>,
) -> Result<Json<Vec<RelatedEntityResponse>>, ApiError> {
    let pool = state.require_db()?;

    let type_filter = match query.entity_type.as_deref() {
        Some(raw) if !raw.trim().is_empty() => Some(validate_entity_type(raw)?),
        _ => None,
    };

    let entities = sqlx::query_as::<_, RelatedEntityResponse>(
        "SELECT id, user_id, name, entity_type, notes, created_at, updated_at
         FROM related_entities
         WHERE user_id = $1
           AND ($2::TEXT IS NULL OR entity_type = $2)
         ORDER BY entity_type ASC, name ASC",
    )
    .bind(auth_user.user_id)
    .bind(type_filter)
    .fetch_all(pool)
    .await
    .map_err(|err| ApiError::Internal(err.to_string()))?;

    Ok(Json(entities))
}

async fn get_entity(
    State(state): State<AppState>,
    auth_user: AuthUser,
    Path(entity_id): Path<Uuid>,
) -> Result<Json<RelatedEntityResponse>, ApiError> {
    let pool = state.require_db()?;
    let entity = fetch_owned_entity(pool, entity_id, auth_user.user_id).await?;
    Ok(Json(entity))
}

async fn update_entity(
    State(state): State<AppState>,
    auth_user: AuthUser,
    Path(entity_id): Path<Uuid>,
    Json(payload): Json<UpdateEntityRequest>,
) -> Result<Json<RelatedEntityResponse>, ApiError> {
    let pool = state.require_db()?;

    let existing = fetch_owned_entity(pool, entity_id, auth_user.user_id).await?;

    let name = match payload.name {
        Some(raw) => validate_name(&raw)?,
        None => existing.name,
    };
    let entity_type = match payload.entity_type.as_deref() {
        Some(raw) => validate_entity_type(raw)?,
        None => existing.entity_type,
    };
    let notes = match payload.notes {
        Some(raw) => clean_optional_text(Some(raw)),
        None => existing.notes,
    };

    let update_result = sqlx::query_as::<_, RelatedEntityResponse>(
        "UPDATE related_entities
         SET name = $1,
             entity_type = $2,
             notes = $3,
             updated_at = NOW()
         WHERE id = $4 AND user_id = $5
         RETURNING id, user_id, name, entity_type, notes, created_at, updated_at",
    )
    .bind(&name)
    .bind(&entity_type)
    .bind(&notes)
    .bind(entity_id)
    .bind(auth_user.user_id)
    .fetch_one(pool)
    .await;

    let updated = match update_result {
        Ok(row) => row,
        Err(sqlx::Error::Database(db_err)) if db_err.code().as_deref() == Some("23505") => {
            return Err(ApiError::Conflict(
                "an entity with that name and type already exists".to_string(),
            ));
        }
        Err(err) => return Err(ApiError::Internal(err.to_string())),
    };

    Ok(Json(updated))
}

async fn delete_entity(
    State(state): State<AppState>,
    auth_user: AuthUser,
    Path(entity_id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    let pool = state.require_db()?;

    let result = sqlx::query("DELETE FROM related_entities WHERE id = $1 AND user_id = $2")
        .bind(entity_id)
        .bind(auth_user.user_id)
        .execute(pool)
        .await
        .map_err(|err| ApiError::Internal(err.to_string()))?;

    if result.rows_affected() == 0 {
        return Err(ApiError::NotFound("entity not found".to_string()));
    }

    Ok(StatusCode::NO_CONTENT)
}

async fn link_entity_to_quest(
    State(state): State<AppState>,
    auth_user: AuthUser,
    Path((quest_id, entity_id)): Path<(Uuid, Uuid)>,
) -> Result<StatusCode, ApiError> {
    let pool = state.require_db()?;

    let owns_quest: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM quests WHERE id = $1 AND user_id = $2)")
            .bind(quest_id)
            .bind(auth_user.user_id)
            .fetch_one(pool)
            .await
            .map_err(|err| ApiError::Internal(err.to_string()))?;

    if !owns_quest {
        return Err(ApiError::NotFound("quest not found".to_string()));
    }

    let _entity = fetch_owned_entity(pool, entity_id, auth_user.user_id).await?;

    sqlx::query(
        "INSERT INTO quest_entities (quest_id, entity_id)
         VALUES ($1, $2)
         ON CONFLICT (quest_id, entity_id) DO NOTHING",
    )
    .bind(quest_id)
    .bind(entity_id)
    .execute(pool)
    .await
    .map_err(|err| ApiError::Internal(err.to_string()))?;

    Ok(StatusCode::NO_CONTENT)
}

async fn unlink_entity_from_quest(
    State(state): State<AppState>,
    auth_user: AuthUser,
    Path((quest_id, entity_id)): Path<(Uuid, Uuid)>,
) -> Result<StatusCode, ApiError> {
    let pool = state.require_db()?;

    let result = sqlx::query(
        "DELETE FROM quest_entities qe
         USING quests q
         WHERE qe.quest_id = q.id
           AND qe.quest_id = $1
           AND qe.entity_id = $2
           AND q.user_id = $3",
    )
    .bind(quest_id)
    .bind(entity_id)
    .bind(auth_user.user_id)
    .execute(pool)
    .await
    .map_err(|err| ApiError::Internal(err.to_string()))?;

    if result.rows_affected() == 0 {
        return Err(ApiError::NotFound(
            "quest-entity link not found".to_string(),
        ));
    }

    Ok(StatusCode::NO_CONTENT)
}

async fn fetch_owned_entity(
    pool: &sqlx::PgPool,
    entity_id: Uuid,
    user_id: Uuid,
) -> Result<RelatedEntityResponse, ApiError> {
    sqlx::query_as::<_, RelatedEntityResponse>(
        "SELECT id, user_id, name, entity_type, notes, created_at, updated_at
         FROM related_entities
         WHERE id = $1 AND user_id = $2",
    )
    .bind(entity_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await
    .map_err(|err| ApiError::Internal(err.to_string()))?
    .ok_or_else(|| ApiError::NotFound("entity not found".to_string()))
}

fn validate_name(raw: &str) -> Result<String, ApiError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 120 {
        return Err(ApiError::BadRequest(
            "name must be between 1 and 120 characters".to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

fn validate_entity_type(raw: &str) -> Result<String, ApiError> {
    let normalized = raw.trim().to_uppercase();
    match normalized.as_str() {
        "PERSON" | "PET" | "PLACE" | "ITEM" | "OTHER" => Ok(normalized),
        _ => Err(ApiError::BadRequest(
            "entity_type must be one of: PERSON, PET, PLACE, ITEM, OTHER".to_string(),
        )),
    }
}

fn clean_optional_text(raw: Option<String>) -> Option<String> {
    raw.and_then(|value| {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    })
}
