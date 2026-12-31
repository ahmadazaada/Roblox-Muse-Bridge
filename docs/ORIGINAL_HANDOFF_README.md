# Roblox Muse Bridge — Codex handoff

A Windows desktop connection manager for Roblox Studio MCP and Muse AI.

This **private development handoff** prepares the migration from the Electron v0.2.0 MVP to a lighter Rust + Tauri application. It is not a Rust implementation, a production release, or an installer.

## Start here
1. Extract this archive into a NEW folder on Windows. Do not overwrite the working v0.2.0 installation.
2. Open that folder as a workspace in Codex local.
3. Read `AGENTS.md`, `START_CODEX.md`, and all files in `docs/`. Then inspect `legacy-electron/`.
4. Before initializing or pushing a Git repository, review the contents, ownership, and license of dependencies. Start privately; public release is gated on security and Windows acceptance.
5. Use the prompt in `START_CODEX.md` to begin the implementation.

## Contents
- `legacy-electron/`: exact v0.2.0 source snapshot supplied by the earlier Codex turn (including tests and locked dependencies). This is the reference implementation and fallback.
- `docs/HANDOFF.md`: observed Windows results, failure history, and diagnostic priorities.
- `docs/ARCHITECTURE.md`: target Rust/Tauri design and migration plan.
- `docs/UI_UX.md`: original, restrained desktop design brief.
- `docs/ACCEPTANCE.md`: required validation and reproducible checks.
- `docs/RELEASE.md`: community/GitHub preparation and licensing/security release gates.

No tokens, temporary tunnel hostnames, private project names/IDs, Windows account names, installed dependencies, or compiled executables are intentionally included. The baseline source still contains historical default local paths and generic project instructions; generalize them before publishing. Local ad hoc patches and installed files on the user's computer were not available for inspection and are not included.

The owner wants a GitHub-ready open-source app. The migration should occur in a new branch, with the existing working fallback preserved.
