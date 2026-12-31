# Engineering audit — migration checkpoint (2026-12-27)

Windows follow-up and updated release blockers are recorded in [Windows verification](VERIFICATION_WINDOWS_M2.md). The historical Linux results below describe the earlier checkpoint.

**Evidence:** extracted the private handoff into a new Linux workspace; reviewed AGENTS, START_CODEX, README, all five handoff docs, Electron main/preload/renderer/HTML/CSS, lib controller/core, native JobRunner, scripts, tests, legacy docs and package lock metadata (392 entries, all non-root entries have integrity/resolved; exact Supergateway 4.5.0). No existing .git or remote was present. No existing Windows installation or Roblox project was accessed. No push, publication, active bridge interruption, or game-write calls.

## M0 findings (static source inspection + replay)
| Priority | Finding | Required fix |
| --- | --- | --- |
| High | Public retry collapses DNS/TCP/TLS/HTTP failure into generic fetch error; retry budget can exceed 60 s because a full probe starts near deadline. | Stage-specific codes and total deadlines; capture safe evidence on actual Windows endpoint. |
| High | Tunnel parser accepts a hostname anywhere in log output and controller overwrites candidate; registration is independent but not tied to authoritative URL banner. | Accept only exact announcement format, latch first candidate, reject conflicting candidate, separate registration. |
| High | Port-free test is TOCTOU; gateway listening text + server identity does not prove ownership. | Use independently held loopback listener/auth boundary or robust Windows owner check; never launch public tunnel until verified. |
| High | Child cleanup relies on C# helper and root exit; actual tree termination and assignment race need Windows tests. | Atomic job assignment or suspended create/assign/resume, handle-only cleanup and process tree evidence. |
| High | Public endpoint grants broad tool access; discovery is not authorization. | Fail-closed auth and separately review tool permissions. |
| Medium | initialize accepts any string version, tools/list lacks initialized notification and session header handling. | Correlate RPC, bound body and stream, negotiate explicit versions, retain optional session header within one probe. |
| Medium | Generic redaction still risks unexpected raw messages/paths/endpoints. | Structured enum events only, bounded ring and sanitized codes, no arbitrary raw logs. |
| Medium | Local ad hoc Windows build path may differ from package. | Identify running EXE, version, SHA256 and cloudflared version locally without logging absolute paths. |

No root cause claimed. A historical public success plus later failure does not establish DNS, TLS, gateway or tunnel as cause.

## Replay in current Linux workspace
Node v24.24.0, npm 11.21.3, Linux x86_64. `npm ci --ignore-scripts --no-audit --no-fund` succeeded (391 packages); `npm test` in legacy-electron: **13/13 passed** including pinned Supergateway + synthetic stdio fixture. No Electron runtime or Windows GUI tested. No live public tunnel started. This does NOT reproduce the intermittent live Cloudflare issue.

## Plan / release gates
- **M0** Source and local fixture replay complete. Live baseline reproduction still BLOCKED on actual Windows and owner permission to interrupt an active bridge if needed. Use new read-only diagnostic CLI on a test session only.
- **M1** Portable Rust core, strict state reducer, structured diagnostics, typed config, secure OS credential boundary, Tauri preflight shell. Lock dependencies, test on Linux and cross-check Windows when possible.
- **M2** Native owned process tree, pinned Node+Supergateway compatibility and local auth ownership. No public launch from the checkpoint until these pass Windows smoke.
- **M3** Timed Quick Tunnel verification, recovery and real Muse read-only acceptance, actual Windows performance comparison.
- **M4** Final UI, bilingual accessibility, screenshot/resize checks, copy/rotation.
- **M5** Windows clean machines, signed packaging, dependency/license audit and GitHub readiness; no publication without approval.

## Documentation consulted
- https://v2.tauri.app/start/prerequisites/ — Windows needs MSVC C++ build tooling, Rust MSVC toolchain and WebView2.
- https://v2.tauri.app/security/csp/ and https://v2.tauri.app/security/capabilities/ — configure local CSP and narrow explicit capabilities.
- https://modelcontextprotocol.io/specification/2025-06-18/basic/transports — use optional returned session ID and negotiated protocol header.
- https://learn.microsoft.com/windows/win32/api/dpapi/nf-dpapi-cryptprotectdata — user-scoped protection; no plaintext fallback.
