# Contributing to Quest System

## Branching & Pull Requests
1. Branch from an up-to-date `main` using descriptive prefixes (`feat/`, `fix/`, `chore/`, `docs/`, `refactor/`).
2. Link the related GitHub Issue in your PR description (`Closes #<issue-number>`).
3. Keep PRs focused on a single sub-issue or vertical slice.
4. All required CI and security checks (Trivy, CodeQL, language linters/tests) must pass before merging.

## Commit Style
Use Conventional Commits:
- `feat(backend): add quest CRUD endpoints`
- `fix(android): handle empty recurrence rule in widget`
- `docs(adr): add ADR-001 system architecture`
- `chore(ci): configure Trivy security scan`