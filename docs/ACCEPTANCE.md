# Acceptance and test plan

See [M4 results](VERIFICATION_WINDOWS_M4.md), [M3 results](VERIFICATION_WINDOWS_M3.md) and [M2 results](VERIFICATION_WINDOWS_M2.md) for partial evidence. Use the owner's Windows machine with consent plus a clean VM/Windows CI. Never run game-write tests.

## Baseline reproduction
- [ ] Verify source/build paths and versions; capture actual executable identity.
- [ ] Reproduce v0.2.0 local and public checks and investigate intermittent failure with causal diagnostics.
- [ ] Record stage timings and distinguish stale Muse hostname from bridge failure.

## Unit / integration (automated)
- [ ] Command-line/path safety for spaces, special chars, unicode; trusted paths only.
- [ ] Exact hostname validation, malicious host/redirect refusal, chunked tunnel logs, registration independent of URL, old-generation callback rejection.
- [ ] Auth rejection for missing/wrong keys and acceptance only of valid key; fail closed on unexpected success; no permissive CORS.
- [ ] JSON-RPC correlation, JSON/SSE split chunks, bounded body, malformed/truncated/timeout handling, negotiated protocol and identity, tools/list validation.
- [ ] State transition test: duplicate Connect, Stop at each phase, cancellation during DNS/HTTP/backoff, child exit, reconnect same hostname, changed hostname, exhaustion and stale URL clearing.
- [ ] Token redaction, no secret in exported diagnostics, secure storage failure/rotation.
- [ ] Mock process/tree crash cleanup on Windows; no unrelated process killed; occupied port safely refuses.
- [x] Build and test on Windows using locked dependency versions.
- [x] Verify authenticated synthetic MCP over individually proven sockets with an owned Supergateway.
- [x] Verify session-only Credential Manager round trip, rotation and cleanup.
- [x] Bypass Supergateway on Windows and verify the native backend environment allowlist.
- [x] Verify Cloudflared download, pinned digest, cache reuse and rejection of an invalid entry.

## Windows manual integration
- [ ] Check normal app, no command windows, path detection (including complex user paths), missing deps, port conflict.
- [x] With permitted Studio open, verify local missing/wrong token rejection, initialize, tools/list and list_roblox_studios.
- [x] Verify registered temporary tunnel and public missing/wrong rejection, initialize, initialized, tools/list, read-only call and session DELETE over HTTPS.
- [x] Complete actual Muse read-only protocol verification. Owner-operated MCP 2025-11-25 calls succeeded with persistent authentication, followed by Disconnect and Reconnect at a new hostname.
- [ ] Keep healthy connection for an extended session (proposed at least 30 minutes) and repeat read-only requests; no unnecessary hostname churn.
- [ ] Simulate network interruption; recover same live tunnel when possible; if URL changes, old URL cleared immediately and update notice visible.
- [ ] Repeat Connect/Stop 20 times, cancel each startup phase, close/kill app and inspect owned descendants. Ensure unrelated Studio/game processes survive. Check job assignment failures safely clean up.
- [x] Verify Windows Credential Manager persistence, rotation and deletion on Windows. Clipboard and token-rejection regressions passed. Storage-failure injection remains pending.
- [ ] Verify standard user / clean Windows 10 and 11, WebView2/runtime prerequisites, portable/installer extraction, signed/unsigned behavior, no hardcoded machine paths. If Windows 10 runtime support is unavailable, document actual support instead of claiming it.
- [ ] Compare desktop RAM, full process tree RAM, idle/active CPU, cold startup time, artifact sizes side by side with Electron baseline. Capture methodology.

## Release gate
Actual passed evidence, not unchecked promises. Record build logs and artifact checksums, tests (command/OS/date/version), security/dependency audit status, outstanding issues, license notices, known limitations. Public distribution must be explicitly approved by owner. A failed public auth or unsafe process ownership is a release blocker.
