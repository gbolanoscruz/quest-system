# Security Policy

## Reporting a Vulnerability
Please do **not** open a public GitHub Issue for security vulnerabilities.
Report security issues privately via GitHub Security Advisories (**Security → Advisories → Report a vulnerability**) on this repository.

## Security Controls
- Branch protection via GitHub Rulesets on `main` (PR required, direct pushes blocked).
- Automated filesystem and container scanning via **Trivy** on every Pull Request.
- Static analysis via **CodeQL**, **Dependabot**, and **Secret Scanning** with push protection.
- Zero hardcoded credentials: all runtime secrets are injected via environment variables and GitHub Actions Secrets / OIDC.