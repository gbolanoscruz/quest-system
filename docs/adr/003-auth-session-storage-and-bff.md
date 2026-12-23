# ADR-003: Cross-Platform JWT Storage & Next.js BFF Session Strategy

- **Status:** Accepted
- **Date:** 2026-12-18
- **Deciders:** `@gbolanoscruz`, `@TheRealAlendwarf`

## Context

Quest System exposes a single Rust/Axum REST API (`backend/`) deployed on Google Cloud Run (`*.run.app`) that serves multiple clients:

1. **Web App (`web/` — Next.js)** deployed on Cloudflare (`*.workers.dev` or a separate origin).
2. **Native Android App (`android/` — Kotlin + Jetpack Compose + Room)** running offline-first.
3. **Developer & Future Agent Clients** (OpenAPI/Swagger UI, `curl`, Telegram bot integrations).

Storing JWTs in browser `localStorage` or `sessionStorage` exposes tokens to XSS exfiltration. Conversely, issuing cross-site `HttpOnly` cookies directly from Cloud Run to a different frontend origin (`workers.dev` ↔ `run.app`) triggers third-party cookie blocking (`SameSite=None`) in modern browsers and complicates CORS.

## Decision

We keep the Rust backend strictly **header-based and client-agnostic**, and delegate browser cookie security to a thin **Backend-for-Frontend (BFF)** layer in Next.js:

### 1. Core API (`backend/` — Rust / Axum)
- Continues accepting JWTs exclusively via the standard `Authorization: Bearer <token>` header validated by the `AuthUser` extractor (signed with `jsonwebtoken` v12 using the HMAC-only RustCrypto provider).
- Does **not** manage browser cookies, CSRF tokens, or frontend-specific session mechanics.

### 2. Web Client (`web/` — Next.js BFF Pattern)
- **Never store JWTs in `localStorage`, `sessionStorage`, or JS-readable cookies.**
- Next.js Route Handlers (`/api/auth/login`, `/api/auth/register`, `/api/auth/logout`, and server-side API proxy handlers) act as a same-origin BFF:
  - On login/registration, the Next.js server authenticates against the Rust API and sets the JWT in a first-party cookie with:
    `HttpOnly; Secure; SameSite=Lax; Path=/`
  - Authenticated browser requests call the Next.js BFF, which reads the `HttpOnly` cookie on the server and forwards `Authorization: Bearer <token>` to the Rust API.
  - Logout clears the cookie immediately (`Max-Age=0`).

### 3. Android Client (`android/` — Kotlin)
- Stores the JWT in **Android Keystore-backed encrypted storage** (encrypted `DataStore` or `EncryptedSharedPreferences`).
- Attaches `Authorization: Bearer <token>` via an OkHttp `Interceptor` for all authenticated sync requests.

### 4. Future Hardening (Deferred)
- Short-lived access tokens paired with rotating refresh tokens (tracked separately from `#13`) will plug directly into the same Next.js BFF cookie flow and Android Keystore interceptor without changing client storage boundaries.

## Consequences

### Positive
- **XSS resistance on Web:** Browser JavaScript cannot read the JWT, mitigating token theft via compromised scripts or dependencies.
- **Zero third-party cookie friction:** Because Next.js sets a first-party `SameSite=Lax` cookie on its own origin, auth works reliably on free `$0` domains (`workers.dev` + `run.app`) without requiring a custom root domain.
- **Clean Rust API:** `backend/` stays simple, stateless, and uniform across Web, Android, and Swagger/OpenAPI.

### Negative / Trade-offs
- **Extra hop on Web:** Browser API calls pass through Next.js Route Handlers before reaching Cloud Run, adding minor latency and thin proxy boilerplate in `web/`.
- **CSRF awareness on BFF:** State-changing Next.js BFF routes must keep `SameSite=Lax` (or `Strict`) and validate `Origin`/`Host` headers.