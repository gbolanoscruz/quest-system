# ADR-001: System Architecture & Rust Backend Stack

- **Status:** Accepted
- **Date:** 2026-12-16
- **Deciders:** `@gbolanoscruz`, `@TheRealAlendwarf`

## Context

`quest-system` evolves a legacy desktop To-Do tool (`QuestSystem.exe` + `Data.xls`) into a multi-platform personal executive assistant with:
- Main, Side, and Daily quests with sequential/optional sub-quests and optional start/due dates.
- Standard recurring tasks (daily, weekly, monthly).
- Entity relationships (people, pets, places, items) and multimedia attachments (audio, photos, video).
- An always-visible Android Home Screen Widget and exact local notifications.
- Voice-driven AI task creation (human-in-the-loop approval), Telegram bot access, Google Calendar integration, and a web interface.

The architecture must run on a **$0/month cloud budget** while supporting scale-to-zero containers, low cold-start latency, and strong security boundaries.

## Decision

Adopt a **centralized API + multi-client monorepo** with a **Rust** backend:

1. **Backend (`backend/`):** **Rust** using `axum` (HTTP), `tokio` (async runtime), `sqlx` (PostgreSQL driver + compile-time checked queries & SQL migrations), `serde` + `utoipa` (OpenAPI/Swagger), `argon2` + `jsonwebtoken` v10 (auth; RustCrypto backend, with default PEM parsing disabled), and `rrule` (RFC 5545 recurrence rules). Deployed to **Google Cloud Run** (`--min-instances=0`) as a minimal container image.
2. **Database:** **Neon Serverless PostgreSQL** with `pgvector` enabled for future semantic memory across prior AI chats, avoiding a separate vector database.
3. **Media Storage:** **Cloudflare R2** using backend-issued presigned URLs so binary uploads (audio, photos, video) bypass the API container and PostgreSQL.
4. **Mobile Client (`android/`):** **Native Android** with Kotlin, Jetpack Compose, **Jetpack Glance** (interactive home screen widget), Room (offline-first local cache), `AlarmManager` (exact reminders), and `WorkManager` (recurring sync).
5. **Web Client (`web/`):** **Next.js** (TypeScript + Tailwind CSS) deployed to **Cloudflare Workers**.
6. **AI & Messaging (Phased):** **Gemini API** (native audio understanding + function calling) and **Telegram Bot API** (`teloxide`) chosen over WhatsApp Business API to avoid Meta business verification and per-conversation fees.

## Alternatives Considered

| Option | Pros | Reason Rejected |
| :--- | :--- | :--- |
| **Java 25 (Spring Boot / Quarkus)** | Faster initial delivery due to prior familiarity | Higher cold-start latency and RAM footprint on Cloud Run scale-to-zero; project also serves as a deliberate investment in learning Rust. |
| **100% Local Android App (No Backend)** | Zero cloud complexity | Cannot support multi-device web access, Telegram bot webhooks, or centralized AI agent memory. |
| **WhatsApp Business API** | Ubiquitous messaging app | Requires dedicated business number, Meta approval, and paid conversation tiers; unofficial libraries risk account bans. |

## Consequences

### Positive
- **Sub-100ms cold starts & minimal RAM** on Google Cloud Run with tiny container images.
- **Compile-time safety** across domain models and SQL queries (`sqlx`).
- **Single source of truth** serving Android, Web, and Telegram clients consistently.

### Negative & Mitigations
- **Steeper initial learning curve (Rust borrow checker & async):** Mitigated by strict vertical slicing per phase, starting with a minimal Axum + SQLx skeleton and automated CI (`cargo clippy`, `cargo test`).
- **Multi-client maintenance overhead:** Mitigated by keeping OpenAPI (`utoipa`) contracts versioned and delivering Phase 1 MVP before adding AI/Calendar integrations.