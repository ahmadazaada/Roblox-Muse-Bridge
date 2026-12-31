# M3 Windows verification — 2026-12-27

Windows x64 build 26300, Rust/Cargo 1.101.0, Node 24.22.1 and npm 11.19.1. Used the existing D-drive toolchain, cache, temporary and target directories. Private local Git branch migration/m3.

The final `.\scripts\windows-verify.ps1` run passed with 37 automated checks including two standalone native cases. The final desktop build was 11,480,064 bytes, SHA-256 `BCDBFD3F8621CD13BC5216DA23DC59FDD853C30357A84BCA00B5B14CC2D760B2`. Repeated Connect, Disconnect and normal close with this executable and confirmed the owned backend exited. The measurements below refer to the earlier build identified in the table.

## Scope

The Windows desktop runs a restricted native Rust gateway. It launches the verified StudioMCP executable directly and assigns it to a Job Object at creation. The child inherits only its standard handles, receives four explicitly selected environment variables, and never receives the HTTP bearer credential. The gateway owns its loopback listener for the entire session. There is no separate gateway process to identify or reconnect to.

M3 pins the SHA-256 of the installed StudioMCP build after checking a valid Roblox Corporation Authenticode signature. A changed build requires review and a new pin. The fixed digest is a development limitation. The authenticated gateway permits only list_roblox_studios with empty arguments. Discovery and execution have separate checks.

## Checks

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed |
| `cargo clippy --locked -p bridge-core -p roblox-muse-bridge --all-targets -- -D warnings` | Passed |
| `cargo test --locked -p bridge-core --quiet` | 24 unit, 7 HTTP, 2 Windows job tests, plus two standalone native checks passed. The subprocess helper and idle benchmark are opt-in. |
| `npm run build` and `npm test` | Passed, 2 frontend tests. Node reports experimental TypeScript stripping. |
| `cargo test --locked -p bridge-core --test native_gateway -- --studio-read-only` | Passed on an approved open Studio instance in Edit mode. Checked permissions separately. |
| `cargo test --locked -p bridge-core --test native_gateway -- --cloudflared-check` | Passed with an existing private D-drive directory in RMB_CACHE_DIR. Downloaded and reverified the cached binary. |
| `cargo build --release --locked -p roblox-muse-bridge` | Passed, unsigned desktop development executable. Tested SHA-256 `3E3CCCA67824091AB44CB7B9DFA1817A8002E7AF206582A2410E2A72DAF7839F`. |
| `cargo test --locked -p bridge-core --lib -- --ignored --exact process::tests::supergateway_idle --nocapture` | Passed with RMB_FIXTURE_NODE set to the pinned Node executable and legacy runtime dependencies installed. |

The first synthetic stdio test failed because the Rust test harness wrote non-protocol text to stdout. A dedicated harness-free driver fixed the fixture while retaining strict stdio validation. Tests cover incorrect IDs, oversize input, cross-origin requests, unapproved tool calls, credential isolation, process cleanup and cancellation during a stalled initialization.

The live read-only check discovered 50 tools and allowed one. One sample recorded missing auth rejection in 4 ms, wrong auth rejection in 3 ms, initialize in 2 ms, initialized in 2 ms and tools/list in 3 ms. The fixed list_roblox_studios request succeeded. These are local HTTP timings after backend startup. No place data, credentials or tool payloads were recorded.

Native UI Automation verified Connect, Diagnostics, Disconnect, language switching, reconnect and closing the window while connected. The owned backend exited on both stop paths and Studio remained open. The address and copy action disabled on disconnect. Clipboard writes were left untested to preserve existing clipboard contents. Visual themes, scaling, minimum-size rendering and extended uptime remain open.

## Cloudflared

The verified executable also reported version 2026.12.2 with `--version`. The [official 2026.12.2 Windows x64 asset](https://github.com/cloudflare/cloudflared/releases/tag/2026.12.2) matched the GitHub release API and the local file hash. Size 56,006,800 bytes. SHA-256 `6957105acaf646bd45a85f651057bde93738a7124dc41d6324f8abfe530a7264`. The manager restricts redirects to the GitHub release asset host, checks size and digest, and publishes without replacing existing files. A corrupt cache entry fails closed. The manager is separate from local Connect. No tunnel was started.

## Comparison

| Criterion | Supergateway 4.5.0 | Native Rust M3 |
| --- | --- | --- |
| Process and credentials | Windows PID-based taskkill and inherited gateway environment in the CLI | Job Object handles and explicit child environment |
| Compatibility | Prior M2 synthetic checks passed for the general-purpose gateway | Real Studio passed the restricted JSON POST path. SSE delivery, full tool parity and Muse web compatibility remain unverified. |
| Disk | Node 93,915,464 bytes plus 37,794,432 bytes in the installed runtime module tree | Desktop build 11,481,600 bytes including the native gateway. M2 shell was 8,091,136 bytes. |
| Maintenance | Upstream gateway, Node and npm dependencies, launcher and cleanup integration | Own protocol subset, Windows stdio, tool authorization and reviewed Studio version pins |

The Supergateway idle benchmark used Node permissions with subprocess creation disabled, a synthetic credential and no HTTP traffic. The first run assumed a single job member and failed. The second observed two members. The Node root reached listener readiness in 2,631 ms. After two seconds of settling, the root working set was 92,872,704 bytes and CPU time increased by 0.15625 seconds over ten seconds. The second member was excluded from memory and CPU figures.

The connected Rust desktop process alone measured 33,722,368 bytes and zero reported CPU time increase over ten seconds. A separate ten-second sample of its nine-process tree measured 464,596,992 bytes of summed working set, including 396,726,272 bytes from WebView2, and 0.125 seconds of CPU time. The sum can count shared pages repeatedly. These measurements use different workloads. They do not establish an end-to-end performance advantage over Electron.

The native path is suitable for the tested read-only scope. Full protocol compatibility, comparative active-load measurements, public incident reproduction, tunnel lifecycle and Muse acceptance remain release gates. See the [MCP transport specification](https://modelcontextprotocol.io/specification/2025-06-18/basic/transports) and [Roblox Studio guidance](https://create.roblox.com/docs/studio/mcp).
