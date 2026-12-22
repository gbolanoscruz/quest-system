# Quest System

A personal executive assistant and gamified **Quest Manager** (*Second Brain* + AI Agent) designed to reduce mental load. Inspired by RPG quest trackers, it combines an always-visible **Android Home Screen Widget**, voice-driven AI task capture, recurring habits, entity tagging (people, pets, items), and multi-platform sync on a **$0/month cloud architecture**.

## Architecture

```mermaid
flowchart LR
    Android([Android App + Glance Widget<br/>Kotlin / Compose / AlarmManager]) -->|HTTPS / JWT| API[Quest System API<br/>Rust + Axum + SQLx]
    Web([Web App<br/>Next.js + Tailwind]) -->|HTTPS / JWT| API
    TG([Telegram Bot<br/>Voice & Approvals]) -->|Webhook / Bot API| API

    API -->|SQLx + pgvector| DB[(Neon PostgreSQL<br/>Quests, RRULE, Memory)]
    API -->|Presigned URLs| R2[(Cloudflare R2<br/>Audio / Photo / Video)]
    API -->|Function Calling & Audio| LLM[Gemini API<br/>AI Agent]
    API -->|OAuth 2.0| GCal[Google Calendar API]
```

## Tech Stack

| Layer | Technology | Hosting / Cost |
| :--- | :--- | :--- |
| **Backend API & Agent** | **Rust** (`axum`, `tokio`, `sqlx`, `utoipa`, `rrule`, `argon2`, `jsonwebtoken`) | Google Cloud Run ($0 Always Free) |
| **Database & AI Memory** | PostgreSQL + `pgvector` | Neon Serverless PostgreSQL ($0) |
| **Media Storage** | S3-compatible object storage (presigned URLs) | Cloudflare R2 ($0 — 10 GB) |
| **Mobile App & Widget** | **Android Native** (Kotlin, Jetpack Compose, Jetpack Glance, Room, AlarmManager) | Personal / APK |
| **Web Frontend** | **Next.js** (TypeScript, Tailwind CSS) | Cloudflare Workers ($0) |
| **AI & Messaging (Phase 2+)** | Gemini API (native audio + tool calling), Telegram Bot (`teloxide`), Google Calendar | Free tiers ($0) |
| **DevSecOps & CI/CD** | GitHub Actions, Trivy, CodeQL, Dependabot, GitHub Rulesets | GitHub ($0) |

## Repository Structure

```text
quest-system/
├── .github/
│   ├── pull_request_template.md
│   ├── dependabot.yml
│   └── workflows/               # CI/CD and Trivy security scans
├── backend/                     # Rust (Axum + SQLx) API, recurrence engine & AI agent
├── web/                         # Next.js web interface
├── android/                     # Native Android app + Jetpack Glance home screen widget
├── docs/
│   └── adr/                     # Architecture Decision Records
├── CONTRIBUTING.md
└── SECURITY.md
```
## Backend Local Setup & Current Endpoints

Copy `backend/.env.example` to `backend/.env` (never commit `.env`), configure `DATABASE_URL` and `JWT_SECRET` (32+ characters), and run:

```bash
cd backend
cargo run
```

| Method | Path | Auth | Description |
| :--- | :--- | :---: | :--- |
| `GET` | `/health` | Public | Liveness check |
| `GET` | `/health/ready` | Public | PostgreSQL readiness check |
| `POST` | `/api/auth/register` | Public | Register user (Argon2id) and issue JWT |
| `POST` | `/api/auth/login` | Public | Authenticate user and issue JWT |
| `GET` | `/api/auth/me` | Bearer JWT | Return authenticated user profile |
| `POST` | `/api/quests` | Bearer JWT | Create a quest with optional initial sub-quests |
| `GET` | `/api/quests` | Bearer JWT | List quests (optional `status`, `quest_type`, `entity_id` filters) |
| `GET` / `PATCH` / `DELETE` | `/api/quests/{id}` | Bearer JWT | Retrieve, update, or delete an owned quest |
| `POST` / `PATCH` / `DELETE` | `/api/quests/{id}/sub-quests[/{sub_id}]` | Bearer JWT | Manage sequential and optional sub-quests |
| `POST` / `GET` | `/api/entities` | Bearer JWT | Create or list related entities (`PERSON`, `PET`, `PLACE`, `ITEM`, `OTHER`) |
| `GET` / `PATCH` / `DELETE` | `/api/entities/{id}` | Bearer JWT | Retrieve, update, or delete an owned entity |
| `POST` / `DELETE` | `/api/quests/{quest_id}/entities/{entity_id}` | Bearer JWT | Tag or untag a quest with a related entity |

## Roadmap

- [ ] **Phase 1 — Core & Widget:** Repo bootstrap, Rust/SQLx backend (Auth, Quests, Sub-quests, RRULE recurrences, Entities), Next.js Web MVP, Android App + Glance Widget + Local Alerts.
- [ ] **Phase 2 — AI Assistant & Telegram:** Voice-to-Quest capture with human-in-the-loop approval, Telegram Bot integration, and `pgvector` conversation memory.
- [ ] **Phase 3 — Real-World Context:** Google Calendar sync (birthdays & conflict detection), Cloudflare R2 multimedia attachments, and adaptive AI prioritization.
- [ ] **Phase 4 — Agentic Actions:** Confirmation-gated drafting/sending of messages, reminders, and Android quick-action intents.

## Architecture Decisions
- [ADR-001: System Architecture & Rust Backend Stack](docs/adr/001-system-architecture.md)
- [ADR-002: Domain Model for Quests, Sub-Quests, RRULE Recurrences & Related Entities](docs/adr/002-domain-model-quests-and-entities.md)
- [ADR-003: Cross-Platform JWT Storage & Next.js BFF Session Strategy](docs/adr/003-auth-session-storage-and-bff.md)

## Authors & Credits
- **[@gbolanoscruz](https://github.com/gbolanoscruz)** — Architecture & Engineering
- **[@TheRealAlendwarf](https://github.com/TheRealAlendwarf)** — Co-author, Concept & Product Design
