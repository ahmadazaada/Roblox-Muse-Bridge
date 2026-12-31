# Windows M2 verification — 2026-12-27

Windows x64 build 26300, Rust and Cargo 1.101.0, Node 24.22.1, npm 11.19.1. Used the existing D-drive toolchain, target directory, temporary folder and npm cache. The extracted archive has no Git metadata. Reviewed the handoff, migration notes, Rust and Tauri sources, frontend, scripts, CI and legacy controller, launcher and tests.

## Native checks

Run `.\scripts\windows-verify.ps1` from the workspace with the development environment loaded. Cargo metadata returned the custom target directory. Both release binaries resolved there.

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed |
| `cargo clippy --locked -p bridge-core --all-targets -- -D warnings` | Passed |
| `cargo test --locked -p bridge-core` | 21 unit, 7 HTTP and 2 Windows process tests passed. Two ignored entries cover the subprocess helper and separately invoked gateway fixture. |
| `npm ci --ignore-scripts --no-audit --no-fund`, `npm run build`, `npm test` | Passed, 2 UI tests. Node emitted its experimental TypeScript stripping warning. |
| `npm ci --omit=dev --ignore-scripts --no-audit --no-fund` in legacy-electron | 152 packages, no deprecation warnings |
| `node scripts/supergateway-compat.mjs` | Synthetic stateless MCP passed. Missing and wrong auth, initialize, initialized and tools/list took 15, 3, 175, 56 and 145 ms respectively in one local run. |
| `cargo test --locked -p bridge-core --test windows_job -- --ignored --exact owned_supergateway_discovery` | Passed with explicit fixture Node path, synthetic key and mock stdio. Auth rejection, discovery of one tool and confirmed job cleanup. |
| `cargo build --locked --release -p bridge-core --bin probe` | Passed. SHA256 `A3B448270CFEB440983060723B43C74885993E347470AE1AE0B33B53F49B8742` |
| `cargo build --locked --release -p roblox-muse-bridge` | Passed. Unsigned preflight shell, 8,091,136 bytes. SHA256 `2DCABE43C871EB37D4EDFA30D775FB1DB0D73FF47317C3435D72CF99A15206CE` |
| `npm test` in legacy-electron | 13 passed in a separate run |

The final verification script exited successfully. The hashed build opened a native window and exited after a normal close. The script executed 33 tests, with 13 additional legacy tests run separately.

Credential Manager used a random session-only target. The test checked absence, write/read, replacement, deletion and absence again. Persistent production credentials and rotation through the desktop remain untested.

The native preflight window opened at its configured size. UI Automation confirmed Indonesian and English labels, Tab and Shift+Tab focus, Enter activation and dependency inspection. Windows, Node and the Roblox MCP launcher were detected. Cloudflared was missing. The tested window closed normally. One sample of the shell process alone showed 28,766,208 bytes working set. The sample excludes WebView2 and cannot establish comparative performance. Minimum size, theme rendering, scaling, screen reader checks and full process-tree measurements remain open.

## Dependency and lifecycle audit

The installed Node executable matched the [official Windows x64 checksum](https://nodejs.org/dist/v24.22.1/SHASUMS256.txt) and Windows reported a valid Authenticode signature. The fixture pins this executable. The npm lockfile covers package integrity during installation. Production still needs a trusted complete inventory and stable staging through launch.

The legacy lockfile marks all four deprecated packages as development dependencies. `npm ls boolean glob inflight rimraf --all` traced boolean to global-agent, glob and inflight to asar and rimraf to temp through electron-winstaller. These belong to Electron packaging. The fixture install omits them. The legacy lockfile retains them for the fallback build.

The first owned fixture failed at initialize with InvalidRpc. Supplying ComSpec to the restricted environment allowed the fixed synthetic stdio command to run. The script also needed to select the first Node executable when PATH returned multiple matches.

Supergateway's `dist/lib/ownedChildProcesses.js` invokes taskkill by PID on Windows. Its own comments describe a PID reuse race. The CLI string command runs through a shell and inherits the gateway environment. Before production, establish handle-based cleanup throughout the tree and prevent token inheritance by the backend. Keep the direct diagnostic path separate from owned connections.

## Remaining work

The historical public failure remains unconfirmed. The legacy retry loop loses the underlying transport cause and can start a full probe near the deadline. Reproduce on an approved isolated endpoint with registration, DNS, TCP, TLS and HTTP evidence. A successful local fixture cannot identify the live cause.

After sidecar containment and provenance checks, confirm the permitted open place and perform read-only Studio verification. Then exercise reconnect, cancellation and desktop Connect/Disconnect. Public exposure, Muse verification, packaging, license review and clean-machine acceptance remain gated.
