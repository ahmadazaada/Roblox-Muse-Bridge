# Rust/Tauri migration proposal

This document records the original design. See [M3 verification](VERIFICATION_WINDOWS_M3.md) for the current implementation. Verify current official documentation and crate versions locally, pin the chosen toolchain/dependencies, and document changes. Do not claim resource improvements until measured.

## Goals
- Native Rust async connection manager with reliable Windows process ownership.
- Lightweight, original desktop interface; minimal web dependencies. Tauri with system WebView2 on Windows is the proposed shell, not a guarantee of zero installation prerequisites.
- Maintain compatibility with the existing proven Supergateway 4.5.0/Roblox stdio contract, 50 discovered tools (actual count may vary).
- One-click setup with validated dependencies and explicit security boundaries.
- Reliable, diagnosable Quick Tunnel, optional Named Tunnel later; no promise of persistent public availability.
- Repeatable build and community distribution.

## Layering
Suggested layout (adapt after audit):
- src-tauri/src/main.rs, commands.rs: wiring and narrowly scoped Tauri commands.
- config.rs: typed schema, path discovery, persisted nonsecret preferences.
- credentials.rs: DPAPI or Credential Manager; per-user token; no plaintext fallback; rotation and migration.
- process.rs: Windows Job Objects, suspended child creation/assignment then resume (or documented atomic job assignment where supported), noninheritable job handle, EOF/quit/crash cleanup, no global kill. Typed command construction and explicit trusted paths.
- gateway.rs: pinned verified sidecar/runtime; loopback auth; port conflict; bounded local probes.
- tunnel.rs: owned cloudflared, structured log parsing, registration, health/recovery, generation handling.
- mcp.rs: HTTP + SSE JSON-RPC initialize, protocol and response-id validation, tools/list first-page/pagination where needed; no game mutations.
- connection.rs: single state machine, cancellation, retry policies, supervisor.
- diagnostics.rs: safe structured events, stage timing, bounded ring buffer, export redaction.
- src/: tiny TypeScript interface; CSS design tokens; no remote content or arbitrary frontend shell.
- tests/: Rust unit/integration, mock child/MCP/tunnel fixtures, Windows-specific smoke.
- docs/: setup, architecture, troubleshooting, security, releases.

## Process and transport
Muse → Quick/Named Tunnel → authenticated loopback HTTP transport → stdio MCP → Roblox Studio.
Use a pinned trusted distribution of Supergateway and Node initially; evaluate sidecar runtime and licenses. Do not auto-download and execute latest npx packages at runtime. Avoid shell injection (spaces, Unicode, ampersands, %, parentheses); use fixed launcher and validated absolute paths. Test commands without actual Roblox content. Port preflight alone is not proof of endpoint ownership: consider a separately owned listener/auth proxy or dynamic private port, and verify ownership robustly. Never tunnel an unrelated process.

Token: generate cryptographically secure random bytes; store protected via DPAPI or OS credential manager. Pass only to required gateway, not args or raw diagnostics; avoid forwarding to Roblox. No insecure fallback. Copy intentionally with optional timed clearing; disclose clipboard manager limits. Frontend does not need token in DOM. Rotation must stop/invalidate old session. Never follow redirects to send bearer token. Fail closed if missing/wrong auth returns success; consider strict method-level filtering/permission model for a community release. Hiding tools in discovery is not enforcement.

HTTP client: evaluate rustls/native roots as appropriate without disabling verification. Use proper DNS resolution, explicit endpoint restrictions, finite connect/request/stream deadlines, body limits, cancellation, and cause chains. Validate IDs/result/identity for known Roblox backend and protocol version, accept negotiated protocols responsibly. Avoid blocking UI. Support SSE event framing and JSON, cancellation once matching response received. Read-only list is not proof of target place readiness. Don't execute tools itself.

## State contract
Idle → Preflight → LocalStarting → LocalVerified → TunnelStarting → TunnelRegistered → PublicVerifying → Connected
Transient: Degraded/Reconnecting (old URL marked unavailable/not ready; do not show stale green state). Recover same live tunnel if possible; bounded jittered retry. Persistent failure → controlled cleanup/retry or Error. Stop always cancels pending operations and awaits cleanup. Generation identity prevents stale transitions. Repeated Connect is idempotent; settings changes disabled during active generation. Distinguish local failure, tunnel exit, DNS/TLS/HTTP failure, auth security failure, RPC failure. Public URL only copyable after full verification. Warn on any hostname/token change; no automatic Muse config without documented API and user authorization.
Periodic health checks should not flood the backend or create sessions unnecessarily. Test with in-flight Muse operations.

## UI and resource budget
Separate frontend state (public sanitized metadata) from privileged Rust. Narrow Tauri capability allowlist, deny navigation/remote scripts/unsolicited URLs, no shell command exposed to frontend. Provide one Connect/Stop action and dependency prompts. Measure idle/active RAM (desktop plus sidecars separately), install/package size, startup time, and CPU; compare on same Windows machine with legacy baseline. Target smaller desktop footprint rather than promising specific savings.

## Milestones
M0 audit + reproduce intermittent error; add evidence and clean Git branch.
M1 initialize Rust/Tauri project, lock deps, compile basic shell on Windows; implement state, config, credentials.
M2 implement owned processes and MCP health verification with mocks; integrate trusted pinned sidecars; Windows smoke tests.
M3 recovery and actual Quick Tunnel verification; Muse read-only test and stop/reconnect; compare footprint.
M4 UX implementation with screenshots of nonsecret UI; localization, keyboard accessible, error messaging, setup.
M5 build pipeline, packaging/sidecar discovery/licensing, test clean Windows, docs/security/release candidate.
M6 optional Named Tunnel (account/config required), then separately evaluate native Rust MCP gateway after compatibility matrix.

Keep the current Electron source untouched as fallback. If needing to compare or fix legacy behavior, branch/copy and document modifications rather than replacing production artifacts. No public release before acceptance.
