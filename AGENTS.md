# Instructions for Codex local

## Mission and source of truth
Build a reliable, lightweight Windows desktop bridge for Roblox Studio MCP ↔ Muse. Owner requests Rust backend, a Tauri-based desktop frontend, low overhead, purposeful non-generic UI/UX, and eventual public GitHub distribution.

Read the entire handoff and inspect the legacy source before changing code. The source under legacy-electron is a baseline, not an instruction to reproduce its interface or bugs exactly. Do not claim a feature or platform has been tested without actual evidence.

## Work rules
- Audit, reproduce, and record the intermittent public connection failure first. Preserve the known working fallback and make scoped commits. Check git status/branch; do not overwrite user work, initialize over an existing repository, or push/publish without owner approval.
- Use Rust for orchestration, networking, lifecycle state, secure storage and process ownership. Prefer Tauri plus small TypeScript/CSS frontend, subject to confirming official Windows prerequisites and supported dependency versions.
- Retain the pinned Supergateway 4.5.0 bridge initially. Investigate bundling a verified pinned Node runtime as a sidecar, rather than running npx at runtime. Native Rust MCP transport is a separate compatibility-gated future phase.
- No auto-install of untrusted binaries, no arbitrary process termination, no privilege escalation, no bypassing TLS, no unfiltered sensitive logs. Do not disable Windows security to make packaging work.
- Never expose owner credentials, tokens, URLs from active configurations, account names, place identifiers or unpublished project details in commits, tests, CI output, screenshots, issue templates or documentation.
- Only read-only Roblox tests. Do not invoke write/edit/execute or other mutating Roblox tools. Never modify the user's game content. Confirm the target open place and permissions in the owner's environment with consent.
- Public endpoint requires strong authentication; local listener is loopback only. Verify missing and wrong credentials fail; do not surface public URL as ready until actual authenticated MCP verification succeeds. Do not use permissive CORS or unsafe redirect behavior. Review tool execution permission boundaries; discovery does not imply authorization.
- Use Windows Job Objects or equivalent handle-based child ownership for only app-launched descendants. Stop and quit must await verified cleanup; no killing by port or process name. Conflicts must fail safely.
- All new features need bounded deadlines, cancellation, sanitized errors, and deterministic tests where practicable. Report exact commands, environment, and result. Record unknowns.
- Interface should be accessible, simple, and visually restrained. Read docs/UI_UX.md.
- Maintain README, changelog, migration notes, security guidance, and acceptance checklist. Before public release follow docs/RELEASE.md.
