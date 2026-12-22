use std::collections::HashMap;

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{get, patch, post},
};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::{AppState, auth::AuthUser, entities::RelatedEntityResponse, error::ApiError};

const MAX_SUB_QUESTS_PER_QUEST: usize = 100;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/quests", post(create_quest).get(list_quests))
        .route(
            "/api/quests/{id}",
            get(get_quest).patch(update_quest).delete(delete_quest),
        )
        .route("/api/quests/{id}/sub-quests", post(create_sub_quest))
        .route(
            "/api/quests/{id}/sub-quests/{sub_id}",
            patch(update_sub_quest).delete(delete_sub_quest),
        )
}

#[derive(Debug, Deserialize)]
pub struct ListQuestsQuery {
    pub status: Option<String>,
    pub quest_type: Option<String>,
    pub entity_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct CreateSubQuestInput {
    pub title: String,
    pub position: Option<i32>,
    #[serde(default)]
    pub is_sequential: bool,
}

#[derive(Debug, Deserialize)]
pub struct CreateQuestRequest {
    pub title: String,
    pub description: Option<String>,
    pub quest_type: Option<String>,
    pub status: Option<String>,
    pub priority: Option<i16>,
    pub estimated_minutes: Option<i32>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub start_at: Option<OffsetDateTime>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub due_at: Option<OffsetDateTime>,
    pub rrule: Option<String>,
    #[serde(default)]
    pub sub_quests: Vec<CreateSubQuestInput>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateQuestRequest {
    pub title: Option<String>,
    pub description: Option<String>,
    pub quest_type: Option<String>,
    pub status: Option<String>,
    pub priority: Option<i16>,
    pub estimated_minutes: Option<i32>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub start_at: Option<OffsetDateTime>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub due_at: Option<OffsetDateTime>,
    pub rrule: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateSubQuestRequest {
    pub title: Option<String>,
    pub position: Option<i32>,
    pub is_sequential: Option<bool>,
    pub is_completed: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct QuestProgress {
    pub completed: usize,
    pub total: usize,
    pub percent: u8,
}

impl QuestProgress {
    fn from_sub_quests(sub_quests: &[SubQuestResponse]) -> Self {
        let total = sub_quests.len();
        let completed = sub_quests.iter().filter(|sq| sq.is_completed).count();
        let percent = completed
            .checked_mul(100)
            .and_then(|numerator| numerator.checked_div(total))
            .and_then(|percent| u8::try_from(percent).ok())
            .unwrap_or(if total == 0 { 0 } else { 100 });

        Self {
            completed,
            total,
            percent,
        }
    }
}

#[derive(Debug, Serialize, FromRow)]
pub struct SubQuestResponse {
    pub id: Uuid,
    pub quest_id: Uuid,
    pub title: String,
    pub position: i32,
    pub is_sequential: bool,
    pub is_completed: bool,
    #[serde(with = "time::serde::rfc3339::option")]
    pub completed_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, FromRow)]
struct QuestRow {
    id: Uuid,
    user_id: Uuid,
    title: String,
    description: Option<String>,
    quest_type: String,
    status: String,
    priority: i16,
    estimated_minutes: Option<i32>,
    start_at: Option<OffsetDateTime>,
    due_at: Option<OffsetDateTime>,
    rrule: Option<String>,
    completed_at: Option<OffsetDateTime>,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
}

#[derive(Debug, FromRow)]
struct QuestEntityRow {
    quest_id: Uuid,
    id: Uuid,
    user_id: Uuid,
    name: String,
    entity_type: String,
    notes: Option<String>,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
}

#[derive(Debug, Serialize)]
pub struct QuestResponse {
    pub id: Uuid,
    pub user_id: Uuid,
    pub title: String,
    pub description: Option<String>,
    pub quest_type: String,
    pub status: String,
    pub priority: i16,
    pub estimated_minutes: Option<i32>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub start_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub due_at: Option<OffsetDateTime>,
    pub rrule: Option<String>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub completed_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
    pub progress: QuestProgress,
    pub sub_quests: Vec<SubQuestResponse>,
    pub entities: Vec<RelatedEntityResponse>,
}

impl QuestResponse {
    fn from_parts(
        row: QuestRow,
        sub_quests: Vec<SubQuestResponse>,
        entities: Vec<RelatedEntityResponse>,
    ) -> Self {
        let progress = QuestProgress::from_sub_quests(&sub_quests);
        Self {
            id: row.id,
            user_id: row.user_id,
            title: row.title,
            description: row.description,
            quest_type: row.quest_type,
            status: row.status,
            priority: row.priority,
            estimated_minutes: row.estimated_minutes,
            start_at: row.start_at,
            due_at: row.due_at,
            rrule: row.rrule,
            completed_at: row.completed_at,
            created_at: row.created_at,
            updated_at: row.updated_at,
            progress,
            sub_quests,
            entities,
        }
    }
}

async fn create_quest(
    State(state): State<AppState>,
    auth_user: AuthUser,
    Json(payload): Json<CreateQuestRequest>,
) -> Result<(StatusCode, Json<QuestResponse>), ApiError> {
    let pool = state.require_db()?;

    let title = validate_title(&payload.title)?;
    let quest_type = validate_quest_type(payload.quest_type.as_deref().unwrap_or("MAIN"))?;
    let status = validate_status(payload.status.as_deref().unwrap_or("ACTIVE"))?;
    let priority = validate_priority(payload.priority.unwrap_or(2))?;
    validate_estimated_minutes(payload.estimated_minutes)?;
    validate_date_window(payload.start_at, payload.due_at)?;

    if payload.sub_quests.len() > MAX_SUB_QUESTS_PER_QUEST {
        return Err(ApiError::BadRequest(format!(
            "a quest cannot have more than {MAX_SUB_QUESTS_PER_QUEST} sub-quests"
        )));
    }

    let mut validated_sub_quests = Vec::new();
    for (idx, sub) in payload.sub_quests.into_iter().enumerate() {
        let sub_title = validate_title(&sub.title)?;
        let position = sub
            .position
            .unwrap_or_else(|| i32::try_from(idx).unwrap_or(i32::MAX));
        validated_sub_quests.push((sub_title, position, sub.is_sequential));
    }

    let completed_at = if status == "COMPLETED" {
        Some(OffsetDateTime::now_utc())
    } else {
        None
    };

    let mut tx = pool
        .begin()
        .await
        .map_err(|err| ApiError::Internal(err.to_string()))?;

    let quest = sqlx::query_as::<_, QuestRow>(
        "INSERT INTO quests (
            user_id, title, description, quest_type, status, priority,
            estimated_minutes, start_at, due_at, rrule, completed_at
         )
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
         RETURNING id, user_id, title, description, quest_type, status, priority,
                   estimated_minutes, start_at, due_at, rrule, completed_at,
                   created_at, updated_at",
    )
    .bind(auth_user.user_id)
    .bind(&title)
    .bind(clean_optional_text(payload.description))
    .bind(&quest_type)
    .bind(&status)
    .bind(priority)
    .bind(payload.estimated_minutes)
    .bind(payload.start_at)
    .bind(payload.due_at)
    .bind(clean_optional_text(payload.rrule))
    .bind(completed_at)
    .fetch_one(&mut *tx)
    .await
    .map_err(|err| ApiError::Internal(err.to_string()))?;

    let mut sub_quests = Vec::new();
    for (sub_title, position, is_sequential) in validated_sub_quests {
        let inserted = sqlx::query_as::<_, SubQuestResponse>(
            "INSERT INTO sub_quests (quest_id, title, position, is_sequential)
             VALUES ($1, $2, $3, $4)
             RETURNING id, quest_id, title, position, is_sequential, is_completed,
                       completed_at, created_at, updated_at",
        )
        .bind(quest.id)
        .bind(&sub_title)
        .bind(position)
        .bind(is_sequential)
        .fetch_one(&mut *tx)
        .await
        .map_err(|err| ApiError::Internal(err.to_string()))?;
        sub_quests.push(inserted);
    }

    tx.commit()
        .await
        .map_err(|err| ApiError::Internal(err.to_string()))?;

    sub_quests.sort_by_key(|sq| (sq.position, sq.created_at));

    Ok((
        StatusCode::CREATED,
        Json(QuestResponse::from_parts(quest, sub_quests, Vec::new())),
    ))
}

async fn list_quests(
    State(state): State<AppState>,
    auth_user: AuthUser,
    Query(query): Query<ListQuestsQuery>,
) -> Result<Json<Vec<QuestResponse>>, ApiError> {
    let pool = state.require_db()?;

    let status_filter = match query.status.as_deref() {
        Some(raw) if !raw.trim().is_empty() => Some(validate_status(raw)?),
        _ => None,
    };
    let type_filter = match query.quest_type.as_deref() {
        Some(raw) if !raw.trim().is_empty() => Some(validate_quest_type(raw)?),
        _ => None,
    };

    let quests = sqlx::query_as::<_, QuestRow>(
        "SELECT id, user_id, title, description, quest_type, status, priority,
                estimated_minutes, start_at, due_at, rrule, completed_at,
                created_at, updated_at
         FROM quests
         WHERE user_id = $1
           AND ($2::TEXT IS NULL OR status = $2)
           AND ($3::TEXT IS NULL OR quest_type = $3)
           AND (
             $4::UUID IS NULL
             OR EXISTS (
               SELECT 1
               FROM quest_entities qe
               WHERE qe.quest_id = quests.id AND qe.entity_id = $4
             )
           )
         ORDER BY priority ASC, due_at ASC NULLS LAST, created_at DESC",
    )
    .bind(auth_user.user_id)
    .bind(status_filter)
    .bind(type_filter)
    .bind(query.entity_id)
    .fetch_all(pool)
    .await
    .map_err(|err| ApiError::Internal(err.to_string()))?;

    if quests.is_empty() {
        return Ok(Json(Vec::new()));
    }

    let quest_ids: Vec<Uuid> = quests.iter().map(|q| q.id).collect();
    let all_sub_quests = sqlx::query_as::<_, SubQuestResponse>(
        "SELECT id, quest_id, title, position, is_sequential, is_completed,
                completed_at, created_at, updated_at
         FROM sub_quests
         WHERE quest_id = ANY($1)
         ORDER BY position ASC, created_at ASC",
    )
    .bind(&quest_ids)
    .fetch_all(pool)
    .await
    .map_err(|err| ApiError::Internal(err.to_string()))?;

    let mut grouped: HashMap<Uuid, Vec<SubQuestResponse>> = HashMap::new();
    for sq in all_sub_quests {
        grouped.entry(sq.quest_id).or_default().push(sq);
    }

    let all_entities = sqlx::query_as::<_, QuestEntityRow>(
        "SELECT qe.quest_id, e.id, e.user_id, e.name, e.entity_type, e.notes,
                e.created_at, e.updated_at
         FROM quest_entities qe
         INNER JOIN related_entities e ON e.id = qe.entity_id
         WHERE qe.quest_id = ANY($1) AND e.user_id = $2
         ORDER BY e.entity_type ASC, e.name ASC",
    )
    .bind(&quest_ids)
    .bind(auth_user.user_id)
    .fetch_all(pool)
    .await
    .map_err(|err| ApiError::Internal(err.to_string()))?;

    let mut grouped_entities: HashMap<Uuid, Vec<RelatedEntityResponse>> = HashMap::new();
    for row in all_entities {
        grouped_entities
            .entry(row.quest_id)
            .or_default()
            .push(RelatedEntityResponse {
                id: row.id,
                user_id: row.user_id,
                name: row.name,
                entity_type: row.entity_type,
                notes: row.notes,
                created_at: row.created_at,
                updated_at: row.updated_at,
            });
    }

    let response = quests
        .into_iter()
        .map(|q| {
            let subs = grouped.remove(&q.id).unwrap_or_default();
            let ents = grouped_entities.remove(&q.id).unwrap_or_default();
            QuestResponse::from_parts(q, subs, ents)
        })
        .collect();

    Ok(Json(response))
}

async fn get_quest(
    State(state): State<AppState>,
    auth_user: AuthUser,
    Path(quest_id): Path<Uuid>,
) -> Result<Json<QuestResponse>, ApiError> {
    let pool = state.require_db()?;

    let quest = fetch_owned_quest(pool, quest_id, auth_user.user_id).await?;
    let sub_quests = fetch_sub_quests(pool, quest.id).await?;
    let entities = fetch_quest_entities(pool, quest.id, auth_user.user_id).await?;

    Ok(Json(QuestResponse::from_parts(quest, sub_quests, entities)))
}

async fn update_quest(
    State(state): State<AppState>,
    auth_user: AuthUser,
    Path(quest_id): Path<Uuid>,
    Json(payload): Json<UpdateQuestRequest>,
) -> Result<Json<QuestResponse>, ApiError> {
    let pool = state.require_db()?;

    let existing = fetch_owned_quest(pool, quest_id, auth_user.user_id).await?;

    let title = match payload.title {
        Some(raw) => validate_title(&raw)?,
        None => existing.title,
    };
    let description = match payload.description {
        Some(raw) => clean_optional_text(Some(raw)),
        None => existing.description,
    };
    let quest_type = match payload.quest_type.as_deref() {
        Some(raw) => validate_quest_type(raw)?,
        None => existing.quest_type,
    };
    let status = match payload.status.as_deref() {
        Some(raw) => validate_status(raw)?,
        None => existing.status,
    };
    let priority = match payload.priority {
        Some(p) => validate_priority(p)?,
        None => existing.priority,
    };
    let estimated_minutes = match payload.estimated_minutes {
        Some(m) => {
            validate_estimated_minutes(Some(m))?;
            Some(m)
        }
        None => existing.estimated_minutes,
    };
    let start_at = payload.start_at.or(existing.start_at);
    let due_at = payload.due_at.or(existing.due_at);
    validate_date_window(start_at, due_at)?;

    let rrule = match payload.rrule {
        Some(raw) => clean_optional_text(Some(raw)),
        None => existing.rrule,
    };
    let completed_at = if status == "COMPLETED" {
        existing
            .completed_at
            .or_else(|| Some(OffsetDateTime::now_utc()))
    } else {
        None
    };

    let updated = sqlx::query_as::<_, QuestRow>(
        "UPDATE quests
         SET title = $1,
             description = $2,
             quest_type = $3,
             status = $4,
             priority = $5,
             estimated_minutes = $6,
             start_at = $7,
             due_at = $8,
             rrule = $9,
             completed_at = $10,
             updated_at = NOW()
         WHERE id = $11 AND user_id = $12
         RETURNING id, user_id, title, description, quest_type, status, priority,
                   estimated_minutes, start_at, due_at, rrule, completed_at,
                   created_at, updated_at",
    )
    .bind(&title)
    .bind(&description)
    .bind(&quest_type)
    .bind(&status)
    .bind(priority)
    .bind(estimated_minutes)
    .bind(start_at)
    .bind(due_at)
    .bind(&rrule)
    .bind(completed_at)
    .bind(quest_id)
    .bind(auth_user.user_id)
    .fetch_one(pool)
    .await
    .map_err(|err| ApiError::Internal(err.to_string()))?;

    let sub_quests = fetch_sub_quests(pool, updated.id).await?;
    let entities = fetch_quest_entities(pool, updated.id, auth_user.user_id).await?;

    Ok(Json(QuestResponse::from_parts(
        updated, sub_quests, entities,
    )))
}

async fn delete_quest(
    State(state): State<AppState>,
    auth_user: AuthUser,
    Path(quest_id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    let pool = state.require_db()?;

    let result = sqlx::query("DELETE FROM quests WHERE id = $1 AND user_id = $2")
        .bind(quest_id)
        .bind(auth_user.user_id)
        .execute(pool)
        .await
        .map_err(|err| ApiError::Internal(err.to_string()))?;

    if result.rows_affected() == 0 {
        return Err(ApiError::NotFound("quest not found".to_string()));
    }

    Ok(StatusCode::NO_CONTENT)
}

async fn create_sub_quest(
    State(state): State<AppState>,
    auth_user: AuthUser,
    Path(quest_id): Path<Uuid>,
    Json(payload): Json<CreateSubQuestInput>,
) -> Result<(StatusCode, Json<SubQuestResponse>), ApiError> {
    let pool = state.require_db()?;

    let _quest = fetch_owned_quest(pool, quest_id, auth_user.user_id).await?;
    let title = validate_title(&payload.title)?;

    let position = match payload.position {
        Some(pos) => pos,
        None => {
            let next_pos: i32 = sqlx::query_scalar(
                "SELECT COALESCE(MAX(position) + 1, 0) FROM sub_quests WHERE quest_id = $1",
            )
            .bind(quest_id)
            .fetch_one(pool)
            .await
            .map_err(|err| ApiError::Internal(err.to_string()))?;
            next_pos
        }
    };

    let created = sqlx::query_as::<_, SubQuestResponse>(
        "INSERT INTO sub_quests (quest_id, title, position, is_sequential)
         VALUES ($1, $2, $3, $4)
         RETURNING id, quest_id, title, position, is_sequential, is_completed,
                   completed_at, created_at, updated_at",
    )
    .bind(quest_id)
    .bind(&title)
    .bind(position)
    .bind(payload.is_sequential)
    .fetch_one(pool)
    .await
    .map_err(|err| ApiError::Internal(err.to_string()))?;

    Ok((StatusCode::CREATED, Json(created)))
}

async fn update_sub_quest(
    State(state): State<AppState>,
    auth_user: AuthUser,
    Path((quest_id, sub_id)): Path<(Uuid, Uuid)>,
    Json(payload): Json<UpdateSubQuestRequest>,
) -> Result<Json<SubQuestResponse>, ApiError> {
    let pool = state.require_db()?;

    let existing = sqlx::query_as::<_, SubQuestResponse>(
        "SELECT sq.id, sq.quest_id, sq.title, sq.position, sq.is_sequential,
                sq.is_completed, sq.completed_at, sq.created_at, sq.updated_at
         FROM sub_quests sq
         INNER JOIN quests q ON q.id = sq.quest_id
         WHERE sq.id = $1 AND sq.quest_id = $2 AND q.user_id = $3",
    )
    .bind(sub_id)
    .bind(quest_id)
    .bind(auth_user.user_id)
    .fetch_optional(pool)
    .await
    .map_err(|err| ApiError::Internal(err.to_string()))?
    .ok_or_else(|| ApiError::NotFound("sub-quest not found".to_string()))?;

    let title = match payload.title {
        Some(raw) => validate_title(&raw)?,
        None => existing.title,
    };
    let position = payload.position.unwrap_or(existing.position);
    let is_sequential = payload.is_sequential.unwrap_or(existing.is_sequential);
    let is_completed = payload.is_completed.unwrap_or(existing.is_completed);

    if is_completed && is_sequential {
        let has_incomplete_prior: bool = sqlx::query_scalar(
            "SELECT EXISTS(
                SELECT 1
                FROM sub_quests
                WHERE quest_id = $1
                  AND is_sequential = TRUE
                  AND is_completed = FALSE
                  AND position < $2
                  AND id <> $3
             )",
        )
        .bind(quest_id)
        .bind(position)
        .bind(sub_id)
        .fetch_one(pool)
        .await
        .map_err(|err| ApiError::Internal(err.to_string()))?;

        if has_incomplete_prior {
            return Err(ApiError::Conflict(
                "cannot complete sequential sub-quest before earlier sequential steps are completed"
                    .to_string(),
            ));
        }
    }

    let completed_at = if is_completed {
        existing
            .completed_at
            .or_else(|| Some(OffsetDateTime::now_utc()))
    } else {
        None
    };

    let updated = sqlx::query_as::<_, SubQuestResponse>(
        "UPDATE sub_quests
         SET title = $1,
             position = $2,
             is_sequential = $3,
             is_completed = $4,
             completed_at = $5,
             updated_at = NOW()
         WHERE id = $6 AND quest_id = $7
         RETURNING id, quest_id, title, position, is_sequential, is_completed,
                   completed_at, created_at, updated_at",
    )
    .bind(&title)
    .bind(position)
    .bind(is_sequential)
    .bind(is_completed)
    .bind(completed_at)
    .bind(sub_id)
    .bind(quest_id)
    .fetch_one(pool)
    .await
    .map_err(|err| ApiError::Internal(err.to_string()))?;

    Ok(Json(updated))
}

async fn delete_sub_quest(
    State(state): State<AppState>,
    auth_user: AuthUser,
    Path((quest_id, sub_id)): Path<(Uuid, Uuid)>,
) -> Result<StatusCode, ApiError> {
    let pool = state.require_db()?;

    let result = sqlx::query(
        "DELETE FROM sub_quests sq
         USING quests q
         WHERE sq.quest_id = q.id
           AND sq.id = $1
           AND sq.quest_id = $2
           AND q.user_id = $3",
    )
    .bind(sub_id)
    .bind(quest_id)
    .bind(auth_user.user_id)
    .execute(pool)
    .await
    .map_err(|err| ApiError::Internal(err.to_string()))?;

    if result.rows_affected() == 0 {
        return Err(ApiError::NotFound("sub-quest not found".to_string()));
    }

    Ok(StatusCode::NO_CONTENT)
}

async fn fetch_owned_quest(
    pool: &sqlx::PgPool,
    quest_id: Uuid,
    user_id: Uuid,
) -> Result<QuestRow, ApiError> {
    sqlx::query_as::<_, QuestRow>(
        "SELECT id, user_id, title, description, quest_type, status, priority,
                estimated_minutes, start_at, due_at, rrule, completed_at,
                created_at, updated_at
         FROM quests
         WHERE id = $1 AND user_id = $2",
    )
    .bind(quest_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await
    .map_err(|err| ApiError::Internal(err.to_string()))?
    .ok_or_else(|| ApiError::NotFound("quest not found".to_string()))
}

async fn fetch_sub_quests(
    pool: &sqlx::PgPool,
    quest_id: Uuid,
) -> Result<Vec<SubQuestResponse>, ApiError> {
    sqlx::query_as::<_, SubQuestResponse>(
        "SELECT id, quest_id, title, position, is_sequential, is_completed,
                completed_at, created_at, updated_at
         FROM sub_quests
         WHERE quest_id = $1
         ORDER BY position ASC, created_at ASC",
    )
    .bind(quest_id)
    .fetch_all(pool)
    .await
    .map_err(|err| ApiError::Internal(err.to_string()))
}

async fn fetch_quest_entities(
    pool: &sqlx::PgPool,
    quest_id: Uuid,
    user_id: Uuid,
) -> Result<Vec<RelatedEntityResponse>, ApiError> {
    sqlx::query_as::<_, RelatedEntityResponse>(
        "SELECT e.id, e.user_id, e.name, e.entity_type, e.notes, e.created_at, e.updated_at
         FROM quest_entities qe
         INNER JOIN related_entities e ON e.id = qe.entity_id
         WHERE qe.quest_id = $1 AND e.user_id = $2
         ORDER BY e.entity_type ASC, e.name ASC",
    )
    .bind(quest_id)
    .bind(user_id)
    .fetch_all(pool)
    .await
    .map_err(|err| ApiError::Internal(err.to_string()))
}

fn validate_title(raw: &str) -> Result<String, ApiError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 200 {
        return Err(ApiError::BadRequest(
            "title must be between 1 and 200 characters".to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

fn validate_quest_type(raw: &str) -> Result<String, ApiError> {
    let normalized = raw.trim().to_uppercase();
    match normalized.as_str() {
        "MAIN" | "SIDE" | "DAILY" => Ok(normalized),
        _ => Err(ApiError::BadRequest(
            "quest_type must be one of: MAIN, SIDE, DAILY".to_string(),
        )),
    }
}

fn validate_status(raw: &str) -> Result<String, ApiError> {
    let normalized = raw.trim().to_uppercase();
    match normalized.as_str() {
        "ACTIVE" | "COMPLETED" | "ARCHIVED" | "DRAFT_AI" => Ok(normalized),
        _ => Err(ApiError::BadRequest(
            "status must be one of: ACTIVE, COMPLETED, ARCHIVED, DRAFT_AI".to_string(),
        )),
    }
}

fn validate_priority(priority: i16) -> Result<i16, ApiError> {
    if !(1..=4).contains(&priority) {
        return Err(ApiError::BadRequest(
            "priority must be between 1 and 4".to_string(),
        ));
    }
    Ok(priority)
}

fn validate_estimated_minutes(estimated_minutes: Option<i32>) -> Result<(), ApiError> {
    if let Some(minutes) = estimated_minutes
        && minutes <= 0
    {
        return Err(ApiError::BadRequest(
            "estimated_minutes must be greater than 0".to_string(),
        ));
    }
    Ok(())
}

fn validate_date_window(
    start_at: Option<OffsetDateTime>,
    due_at: Option<OffsetDateTime>,
) -> Result<(), ApiError> {
    if let (Some(start), Some(due)) = (start_at, due_at)
        && due < start
    {
        return Err(ApiError::BadRequest(
            "due_at cannot be earlier than start_at".to_string(),
        ));
    }
    Ok(())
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
