# ADR-002: Domain Model for Quests, Sub-Quests, RRULE Recurrences & Related Entities

- **Status:** Accepted
- **Date:** 2026-12-17
- **Deciders:** `@gbolanoscruz`, `@TheRealAlendwarf`

## Context

Quest System models everyday responsibilities, long-term goals, and habits as an RPG-inspired quest log while preparing the foundation for an AI executive assistant (Phase 2–3). The domain model must support:

1. **Flexible scheduling:** Many tasks have no hard deadline, while others have a start window (`start_at`), a due date (`due_at`), or both.
2. **Structured progress:** Complex quests require ordered sub-steps where some steps depend strictly on completing prior steps, while others can be checked off in any order.
3. **Recurring routines:** Daily, weekly, and monthly habits must track completion history over time without duplicating quest definitions prematurely.
4. **Contextual linking:** Quests often involve specific people, pets, places, or items (e.g., *"Take Milo to the vet"*, *"Renew passport"*), which enables filtering and future AI context retrieval.
5. **Human-in-the-loop AI safety:** When the AI agent extracts tasks from voice notes or Telegram messages, proposed quests must remain separate from active user-confirmed quests until approved.

## Decision

We adopt the relational domain model implemented in `backend/migrations/20261216000001_init_schema.sql`:

### 1. Quests (`quests`)
- **Classification (`quest_type`):**
  - `MAIN` — High-impact objectives and core milestones.
  - `SIDE` — Optional, secondary, or errand-style tasks.
  - `DAILY` — Recurring habits and routine maintenance.
- **Lifecycle (`status`):**
  - `ACTIVE` — Confirmed and visible in the active quest log.
  - `COMPLETED` — Finished (`completed_at` populated).
  - `ARCHIVED` — Dismissed or no longer relevant without losing history.
  - `DRAFT_AI` — Proposed by the AI agent; requires explicit user approval to transition to `ACTIVE`.
- **Prioritization & Scheduling:**
  - `priority`: `SMALLINT` in `1..=4` (`1` = urgent/critical, `2` = normal default, `3` = low, `4` = backlog).
  - `estimated_minutes`: Optional positive integer to support time-blocking and adaptive prioritization.
  - `start_at` and `due_at`: Optional `TIMESTAMPTZ` fields.

### 2. Sub-Quests (`sub_quests`)
- Ordered within a quest by `position` (`INTEGER`).
- Support two modes via `is_sequential`:
  - **Sequential (`is_sequential = true`):** Cannot be marked complete while any earlier sequential sub-quest (`position < current.position`) on the same quest is incomplete. Violations return `409 Conflict`.
  - **Optional / Parallel (`is_sequential = false`):** Can be completed in any order.
- Quest progress is computed dynamically from `completed_sub_quests / total_sub_quests`.

### 3. Recurrences & Completion History (`quests.rrule` + `quest_completions`)
- Recurrence rules are stored as standard **RFC 5545 `RRULE`** strings in `quests.rrule` (e.g., `FREQ=DAILY`, `FREQ=WEEKLY;BYDAY=MO,WE,FR`) rather than custom cron or rigid enum tables.
- Every completion event (especially for recurring quests) appends an immutable record to `quest_completions` (`completed_at`, optional `actual_minutes`), enabling streak calculations, completion analytics, and future AI duration calibration.

### 4. Related Entities (`related_entities` + `quest_entities`)
- Users maintain a lightweight registry of personal entities categorized by `entity_type` (`PERSON`, `PET`, `PLACE`, `ITEM`, `OTHER`) with optional `notes`, unique per `(user_id, name, entity_type)`.
- Quests link to zero or more entities through the many-to-many join table `quest_entities`.

### 5. Strict User Isolation
- All top-level domain tables (`quests`, `related_entities`, `quest_completions`) carry `user_id REFERENCES users(id) ON DELETE CASCADE`.
- Every API operation enforces ownership using the authenticated `AuthUser.user_id` extracted from the Bearer JWT.

## Consequences

### Positive
- **Future-proof for AI & Mobile:** `DRAFT_AI`, `estimated_minutes`, `quest_completions`, and `related_entities` are already in V1 without requiring breaking migrations in Phase 2.
- **Standards-based recurrence:** RFC 5545 `RRULE` is natively understood by calendar ecosystems and Rust/Kotlin/JS libraries.
- **Simple offline sync:** UUID primary keys (`gen_random_uuid()`) and explicit `updated_at` timestamps simplify future Room-based offline-first sync on Android.

### Negative / Trade-offs
- **Application-level sequential enforcement:** The sequential sub-quest ordering rule is enforced in the Rust service layer (and verified by integration tests) rather than a database trigger, keeping SQL simple at the cost of requiring all writes to go through the API.
- **RRULE validation overhead:** Invalid `RRULE` strings must be validated by the backend recurrence engine (`#15`) before persistence.