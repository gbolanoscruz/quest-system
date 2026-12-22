# AGENTS.md — Quest System Coding Agent Guide

This repository (`gbolanoscruz/quest-system`) is developed with a **human-architect + AI-agent execution workflow**. Read this file and `docs/adr/` before modifying code.

## 1. Project Overview & Architecture
- **Goal:** Personal executive assistant and gamified Quest Manager (Second Brain + AI Agent) on a **$0/month cloud stack** (Google Cloud Run + Neon PostgreSQL + Cloudflare Workers/R2).
- **Source of Truth (ADRs):** Always check `docs/adr/` before introducing new patterns or dependencies:
  - `docs/adr/001-system-architecture.md` — Stack, hosting ($0), and DevSecOps choices.
  - `docs/adr/002-domain-model-quests-and-entities.md` — Quests, sub-quests, `RRULE` recurrences, `DRAFT_AI`, and related entities.
  - `docs/adr/003-auth-session-storage-and-bff.md` — Auth token transport (`Authorization: Bearer` in Rust, `HttpOnly` BFF cookies in Next.js, Keystore in Android; never `localStorage`).

## 2. Monorepo Layout
- `backend/` — Rust API (`edition = "2024"`, Axum 0.8, Tokio, SQLx 0.9, PostgreSQL 17). Existing reference modules: `src/auth/`, `src/quests/`, `src/entities/`, `src/error.rs`.
- `web/` — Next.js (TypeScript + Tailwind CSS + Vitest) *(Phase 1 MVP)*.
- `android/` — Native Android (Kotlin, Jetpack Compose, Room, Jetpack Glance Widget) *(Phase 1 MVP)*.
- `docs/adr/` — Architecture Decision Records.
- `scripts/verify.sh` — Unified local verification harness.
- `.github/workflows/` — CI/CD (`ci-backend.yml`, `codeql.yml`, `security-scan.yml`).

## 3. Layer Conventions

### Backend (`backend/` — Rust)
- **No ORM:** Use `sqlx` with parameterized SQL queries (`$1, $2, ...`) and explicit `FromRow` structs. Avoid N+1 queries (batch child records with `ANY($1)` as in `src/quests/mod.rs`).
- **Timestamps:** Standardize on `time::OffsetDateTime` with `#[serde(with = "time::serde::rfc3339")]` (or `::option`). Do **not** add `chrono` unless explicitly required and justified in the PR.
- **Auth & Tenant Isolation:** Protect all user-owned endpoints with `crate::auth::AuthUser` and scope every query/mutation by `user_id = auth_user.user_id`. Return `404 Not Found` (not `403`) when a user accesses another user's resource ID.
- **Error Handling:** Return `Result<..., crate::error::ApiError>` from handlers; never expose raw SQL or internal error strings to clients.
- **Cryptography:**
  - Passwords: `argon2` (Argon2id) inside `tokio::task::spawn_blocking`.
  - JWTs: `jsonwebtoken` v10 with the custom HMAC-only RustCrypto provider in `src/auth/crypto.rs` (`HS256` only; do not enable unused asymmetric algorithms or PEM parsing).
- **Security & CodeQL Hygiene:**
  - Cap user-supplied collection lengths explicitly (e.g., `MAX_SUB_QUESTS_PER_QUEST = 100`) and avoid `Vec::with_capacity(user_len)` to prevent uncontrolled allocation alerts.
  - Use checked arithmetic (`checked_mul`, `checked_div`) for percentage/progress calculations.
- **Migrations:** Never edit a migration file in `backend/migrations/` once merged to `main`. Always create a new timestamped `.sql` migration.
- **Testing & Coverage:** Put integration tests in `backend/tests/`. Tests requiring PostgreSQL must read `DATABASE_URL` and skip cleanly if unset locally. **CI enforces >= 80% line coverage** (`cargo-llvm-cov`) — every new handler, validation branch, and error path must be covered.

### Web (`web/` — Next.js)
- Follow **ADR-003 strictly:** never store JWTs in `localStorage`, `sessionStorage`, or JS-readable cookies. Use Next.js Route Handlers as a same-origin BFF setting `HttpOnly; Secure; SameSite=Lax; Path=/` cookies.
- Keep TypeScript strict (`no any`), write Vitest unit/component tests, and validate external/user URLs before rendering.

### Android (`android/` — Kotlin)
- Offline-first with Room + Retrofit/OkHttp sync; store JWTs exclusively in Android Keystore-backed encrypted storage (`ADR-003`).

## 4. Mandatory Verification Before Committing
Run the harness script from the repository root (start Postgres first via `docker compose -f docker-compose.dev.yml up -d` when running full integration + coverage tests):

```bash
./scripts/verify.sh
```

Or run backend checks directly from `backend/`:
```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## 5. GitHub Issues, Sub-Issues & Projects Workflow
- **Source of Truth:** Work is organized in **GitHub Issues** (Phased Epics broken down into atomic sub-issues) and tracked on the repository's **GitHub Project** board.
- **One Sub-Issue per PR:** Work on **one sub-issue at a time**; never attempt to implement an entire Epic in a single Pull Request.
- **Linking & Auto-Closing:**
  - Include `Closes #<sub-issue-id>` in the PR description when the sub-issue is 100% completed.
  - Use `Refs #<sub-issue-id>` if the PR only completes part of the sub-issue.
  - Do **not** close parent Epics automatically unless this PR resolves the final remaining sub-issue.
- **Out-of-Scope Work & Follow-ups:** Never expand PR scope silently; document uncovered debt or follow-ups in the PR summary so a new sub-issue can be created.
- **No Direct Pushes:** Always work on a feature branch (`feat/...`, `fix/...`, `chore/...`, `docs/...`) and open a PR; human maintainers review and merge all PRs.

## 6. Guardrails (Strict Rules)
- **Never commit secrets:** No `.env`, API keys, tokens, or real credentials. Update `.env.example` when adding environment variables.
- **Conventional Commits:** Use `feat`, `fix`, `docs`, `ci`, `refactor`, `test`, or `chore` with a clear scope (e.g., `feat(recurrence): add RRULE validator and completion history`).
- **Dependencies:** Do not add new crates, npm packages, or Gradle dependencies unless required by the issue; explain why in the PR summary.
- **Docs as Code:** Update `README.md` (endpoints table) or add/update an ADR when changing API contracts or architecture.