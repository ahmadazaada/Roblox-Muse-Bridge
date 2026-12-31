# Contributing

Use a separate branch and locked dependencies. Follow AGENTS.md, the architecture notes and the acceptance checklist. Keep changes scoped and include actual test results.

- Run cargo fmt, cargo clippy, cargo test, npm run build and npm test.
- Use synthetic fixtures for potentially mutating Roblox tools. Live testing must be read-only and explicitly authorized.
- Avoid user-specific paths, credentials, tunnel addresses, game identifiers and raw server responses in changes and reports.
- Preserve the historical Electron reference. It is not the supported build.
- Report vulnerabilities privately as described in SECURITY.md.

Project-authored code is MIT-licensed; third-party terms remain applicable.
