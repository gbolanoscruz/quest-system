Read and follow `AGENTS.md` at the repository root and all ADRs in `docs/adr/` before planning or editing any code.

Before finishing any task:
1. Run `./scripts/verify.sh` (or the equivalent `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, and `cargo test` / `cargo llvm-cov` commands) and fix every error and warning.
2. Keep the PR scoped to a single sub-issue and include `Closes #<id>` (or `Refs #<id>`) in the PR description.
3. Never weaken security controls, never store JWTs in `localStorage`, and never lower the 80% backend coverage gate.