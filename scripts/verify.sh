#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

echo "==> [Backend] Checking formatting..."
(cd "$ROOT_DIR/backend" && cargo fmt --all -- --check)

echo "==> [Backend] Running Clippy..."
(cd "$ROOT_DIR/backend" && cargo clippy --all-targets -- -D warnings)

if [[ -n "${DATABASE_URL:-}" ]] && command -v cargo-llvm-cov >/dev/null 2>&1; then
  echo "==> [Backend] Running tests with 80% line coverage gate..."
  (cd "$ROOT_DIR/backend" && cargo llvm-cov --all-targets --ignore-filename-regex 'main.rs' --fail-under-lines 80 -- --nocapture)
else
  echo "==> [Backend] Running cargo test (set DATABASE_URL + cargo-llvm-cov for full coverage gate)..."
  (cd "$ROOT_DIR/backend" && cargo test -- --nocapture)
fi

if [[ -f "$ROOT_DIR/web/package.json" ]]; then
  echo "==> [Web] Running lint, typecheck, and tests..."
  (cd "$ROOT_DIR/web" && npm run lint && npm run typecheck && npm test)
fi

if [[ -f "$ROOT_DIR/android/gradlew" ]]; then
  echo "==> [Android] Running unit tests and lint..."
  (cd "$ROOT_DIR/android" && ./gradlew testDebugUnitTest lint)
fi

echo "==> All harness checks passed."