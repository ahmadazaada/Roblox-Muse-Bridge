# Engineering handoff (private development, sanitized)

## Product and constraints
The software manages one-click connection of Muse AI web to Roblox Studio through MCP. It is not itself an AI agent. Target Windows x64 first, then evaluate other architectures. Interface English and Indonesian. The owner wants shareable open-source software, not generic flashy UI.

Known working architecture:
Muse → HTTPS Cloudflare Quick Tunnel → Supergateway 4.5.0 (127.0.0.1:8000/mcp, Bearer auth) → Roblox MCP batch launcher → Roblox Studio.
Default Roblox launcher: %LOCALAPPDATA%\Roblox\mcp.bat. Existing Windows setup may have a trusted cloudflared.exe outside the app. Path detection must be dynamic and validated. Preserve manual setup as fallback. Node 24 and Windows PowerShell 5.1 are available on the owner's PC (verify current versions on local startup).

## Evidence from previous development
Original Electron beta (0.1.0) had plaintext token storage, fragile nested cmd quoting, no true health checks, fire-and-forget taskkill, two separate connect buttons, unbounded logs, missing CSP/IPC validation. v0.2.0 source is included.
v0.2.0 introduced native C# JobRunner (Windows job object), DPAPI via Electron safeStorage, loopback port check, fixed launcher, narrow IPC, bounded logs, local/public auth + initialize + tools/list, cancellation and backoff, pinned Electron and Supergateway.

Actually executed earlier in Linux: node --check, npm ci --ignore-scripts, npm test (13/13), production npm audit zero reported, full audit 8 findings (7 moderate/1 high; build dependencies). Exact report under legacy-electron/TEST_REPORT.md. Not a clean security audit.

Owner-provided Windows evidence (2026-12-26):
- npm ci installed 391 packages; npm warned about 8 vulnerabilities and an electron-winstaller install-script approval message.
- npm start opened the application; native JobRunner compiled (command proceeded).
- npm run dist produced unsigned portable x64 EXE; Electron extraction, 7zip and NSIS downloads, and final signing-skipped line completed with prompt returned. Owner also ran the unpacked executable.
- 18:02:44Z: local MCP initialize HTTP 200; missing/wrong token rejected; 50 tools on first page.
- 18:03:45Z: tunnel unavailable; MCP check failed: fetch failed.
- 18:12:40Z: local success; 18:12:47Z: public success, initialize HTTP 200, missing/wrong token rejected, 50 first-page tools.
- 18:15:40Z: another local success (new connect cycle inferred, why it restarted is not established).
- 18:16:41Z: tunnel not ready or disconnected; MCP check failed: fetch failed.
- Muse's final read-only check reported unreachable configured endpoint/empty reply and discovery failure; it claimed no game modification. Last-known place details were not current and are excluded here.
- Manual Quick Tunnel test: cloudflared generated a hostname and registered QUIC connection. DNS, UDP/QUIC, TCP/HTTP2, API prechecks passed. Standalone Node and actual packaged Electron run-as-node could GET the manually created public hostname and received HTTP 502 while origin gateway was stopped, as expected. This does not test the app's POST/auth/initialize path.
- Standalone Node GET to Cloudflare API returned HTTP 405 (API reachable). This does not prove reachability of the particular Quick Tunnel used by the application.
- The user was running an unpacked application from a DIFFERENT directory than the initially extracted source ZIP. The portable executable, unpacked app, and source tree are distinct. Do not patch a folder based on an assumed path; identify the actual process executable path and build identity. A suggested local diagnostic patch was not independently verified as applied. This ZIP preserves the baseline, not any ad hoc edits on the user's PC.
- Screenshot protection was enabled by the baseline. Owner requested easier screenshots. Keep secrets out of renderer state and logs; allow ordinary screenshots of nonsecret UI or provide deliberate privacy settings. Do not require capturing token/screenshots for support.

## Root cause is UNCONFIRMED
Do NOT assume the tunnel hostname changed, Cloudflare failed, DNS was the cause, or Node/Electron itself is broken. One public session worked. Another failed. The generic fetch error lacks stage and underlying cause. The app's public probe and ephemeral tunnel may fail at distinct stages; stale URL configured in Muse is a separate hypothesis.

## Reproduce before changing architecture
1. Identify the actual source path, executable version/hash, Windows version, cloudflared version, and tool prerequisites. Ensure no active Muse operations; confirm permission before stopping the current bridge. Save project and avoid game writes.
2. Start only the test bridge. Local gateway must reject authless and wrong-token requests and accept valid initialize + tools/list. Never send the key to chat or log. Stop safely.
3. Add structured diagnostics: generation id, elapsed stage, selected host classification (URL visible only in UI when ready; redact host in exported logs), registration event, retry count, HTTP status, request stage (missing auth / invalid auth / initialize / tools-list), underlying error code and timeout category. Retain only allowlisted/sanitized cloudflared events. Do not log auth headers, environment, raw JSON payload or credentials.
4. Validate the actual advertised hostname, not merely api.trycloudflare.com. Compare DNS, TCP, TLS and HTTP results using same endpoint and method; compare runtimes if relevant. Stop manual tunnel before starting competing test sessions. A GET 502 with no origin is a reachability test only.
5. Inspect URL parsing: only accept strict Quick Tunnel hostname from authoritative launch output, don't overwrite candidate with unrelated log URL, handle CRLF/chunk splits, registration independently, no redirects or credentials to other hosts. Use metrics/health when supported and verify vendor documentation before assuming semantics.
6. On transient public failure with live gateway and tunnel, retain the tunnel and retry checks with bounded delay/jitter; do not immediately create a new hostname. Distinguish endpoint readiness, backend failure, invalid auth, and exited process. Security failure stops exposure promptly. On sustained failure, restart only owned service and explicitly invalidate old URL. Be careful about capture of stale callbacks, request deadlines, and DNS propagation. Use a single generation/cancellation token.
7. Verify through Muse with current URL and current token from explicit clipboard action. Muse registration is manual, not automatic. Read-only list_roblox_studios/get_studio_state only after permission; confirm currently open place before any future game work. No write calls.
8. Validate Stop, crash cleanup, reconnect and URL change, then document evidence. Quick Tunnels are temporary and should not be presented as stable production hosting; optional Named Tunnel support later may provide stable hostname with account/config requirements.

## Important boundaries
The app has access to powerful MCP tools, including code execution and editing. Treat credentials as privileged. Tool discovery is not a permission allowlist. Do not change the Roblox game, execute code, or publish content. Do not kill unrelated processes or expose the gateway without effective authentication. Preserve owner setup and backups.
## 2026-12-28 — Live mismatch between Muse and bridge status

While the owner reported that Muse could no longer connect, the original desktop and Cloudflared processes remained alive for over 21 minutes. Loopback Cloudflared metrics reported one HA connection, zero closed QUIC connections, zero tunnel request errors, and total requests rising from 242 to 254. The native loopback MCP endpoint returned HTTP 401 without credentials. These observations establish process and local authentication availability, but do not establish Muse-to-endpoint reachability or identify the exact failed request.

Code review identified the 30-second absolute HTTP connection deadline, 30-minute idle session expiry, 16-session capacity, and historical client activity being presented as a live connection. The revised gateway bounds HTTP connections at 120 seconds, header reads at 10 seconds, and session storage at 128 entries. Unfinished handshakes expire after 60 seconds; established sessions survive idle periods and may be reclaimed only under capacity pressure after five minutes of inactivity. Public health failures now expose sanitized codes, and public MCP POST status is observed without storing endpoint, token, session ID or payload. The UI labels observed client activity as historical.

Executed Windows regression commands: `npm run build`, `npm test` (3 passed), `cargo test -p bridge-core` (27 unit tests, 7 HTTP tests, 2 Windows Job tests and native synthetic gateway scenarios passed; optional fixture tests ignored). The revised session test passed with a 31-second synthetic request and an initialized session idle for over 30 minutes. The revised build requires a new owner-controlled Muse test before the intermittent fault can be considered resolved.
