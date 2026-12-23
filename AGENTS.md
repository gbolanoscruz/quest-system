# AGENTS.md — Quest System Coding Agent Guide

This repository (`gbolanoscruz/quest-system`) is developed with a **hybrid human + AI agent workflow**. Read this file and `docs/adr/` before modifying code.

## 1. Project Overview & Architecture
- **Goal:** Personal executive assistant and gamified Quest Manager (Second Brain + AI Agent) on a **$0/month cloud stack**.
- **Source of Truth:** Always check `docs/adr/` before introducing new patterns or dependencies:
  - `docs/adr/001-system-architecture.md` — Stack, hosting ($0), and DevSecOps choices.
  - `docs/adr/002-domain-model-quests-and-entities.md` — Quests, sub-quests, `RRULE` recurrences, `DRAFT_AI`, and related entities.
  - `docs/adr/003-auth-session-storage-and-bff.md` — Auth token transport (`Authorization: Bearer` in Rust, `HttpOnly` BFF cookies in Next.js, Keystore in Android; never `localStorage`).

## 2. Monorepo Layout
- `backend/` — Rust API (`edition = "2024"`, Axum 0.8, Tokio, SQLx, PostgreSQL 17).
- `web/` — Next.js (TypeScript + Tailwind CSS) *(planned)*.
- `android/` — Native Android (Kotlin, Jetpack Compose, Room, Glance Widget) *(planned)*.
- `docs/adr/` — Architecture Decision Records.
- `.github/workflows/` — CI/CD and Trivy security scans.

## 3. Backend (Rust) Conventions
- **No ORM:** Use `sqlx` with parameterized SQL queries (`$1, $2, ...`) and explicit `FromRow` structs.
- **Auth & Tenant Isolation:** Protect all user-owned endpoints with the `crate::auth::AuthUser` Axum extractor and always scope queries by `user_id = auth_user.user_id`.
- **Error Handling:** Return `Result<..., crate::error::ApiError>` from handlers; never expose raw database or internal error strings to clients.
- **Cryptography:**
  - Passwords: `argon2` (Argon2id) executed inside `tokio::task::spawn_blocking`.
  - JWTs: `jsonwebtoken` v12 with a RustCrypto HMAC-only provider (`hmac` + `sha2`); do not enable unused asymmetric algorithms or PEM parsing.
- **Migrations:** Never edit an existing migration file in `backend/migrations/` once merged to `main`. Always create a new timestamped `.sql` migration for schema changes.
- **Testing:** Put integration tests in `backend/tests/`. Tests requiring PostgreSQL must read `DATABASE_URL` and skip cleanly if unset locally while running in full on GitHub Actions CI.

## 4. Mandatory Verification Before Committing
Run these commands from `backend/` and ensure zero errors and zero warnings:

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## 5. GitHub Issues, Sub-Issues & Projects Workflow
- **Source of Truth:** Work is organized in **GitHub Issues** (Phased Epics broken down into atomic sub-issues) and tracked on the repository's **GitHub Project** board.
- **One Sub-Issue per PR:** Work on **one sub-issue at a time**; never attempt to implement an entire Epic in a single Pull Request.
- **Linking & Auto-Closing:**
  - Always include `Closes #<sub-issue-id>` in the PR description when the sub-issue is 100% completed so merging automatically closes it and moves it to **Done** in GitHub Projects.
  - Use `Refs #<sub-issue-id>` instead of `Closes` if the PR only completes part of the sub-issue.
  - Do **not** close parent Epics automatically unless this PR resolves the final remaining sub-issue of that Epic (otherwise leave Epic closure to a human maintainer).
- **Out-of-Scope Work & Follow-ups:** If you uncover technical debt or a deferred requirement (e.g., refresh token rotation), do not expand the PR scope silently — document it in the PR summary so a follow-up sub-issue can be created in GitHub Projects.
- **Board Status & Merges:** If running with GitHub CLI/API access, move the active sub-issue to **In Progress** when starting. Never push directly to `main` or bypass PR checks; human maintainers review and merge all PRs.

## 6. Guardrails (Strict Rules)
- **Never commit secrets:** No `.env`, API keys, tokens, or real credentials. Update `backend/.env.example` when adding new environment variables.
- **Conventional Commits:** Use `feat`, `fix`, `docs`, `ci`, `refactor`, `test`, or `chore` with a clear scope (e.g., `feat(quests): add CRUD endpoints and sequential sub-quests`).
- **Dependencies:** Do not add new crates or npm/Gradle packages unless required by the issue; explain why in the PR summary.
- **Docs as Code:** Update `README.md` (endpoints table) or add/update an ADR when changing API contracts or architecture.