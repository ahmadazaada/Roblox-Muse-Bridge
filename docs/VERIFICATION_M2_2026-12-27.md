# M2 verification — 2026-12-27

Environment: isolated Linux x86_64; Node 24.24.0, npm 11.21.3; Rust/Cargo 1.101.0 from official checksum-verified rustup bootstrap. Workspace was not a Git repo. The owner’s Windows machine and live bridge were not accessed.

| Command | Observed result |
| --- | --- |
| cargo fmt --all -- --check | PASS |
| cargo clippy --locked -p bridge-core --all-targets -- -D warnings | PASS |
| cargo test --locked -p bridge-core | PASS: 19 unit + 7 HTTP integration tests; Windows-only tests excluded by cfg |
| cargo clippy --locked -p bridge-core --no-default-features --target x86_64-pc-windows-msvc --all-targets -- -D warnings | PASS: non-network modules and Windows fixture source type/lint check, no Windows linking or execution |
| cargo check --locked -p bridge-core --target x86_64-pc-windows-msvc | BLOCKED: ring 0.17.14 build requires Windows MSVC tooling; missing lib.exe in Linux. No Windows network build claim. |
| cargo check --locked -p roblox-muse-bridge | PASS: Linux placeholder only |
| npm ci --ignore-scripts; npm run build; npm test | PASS: 2 frontend checks. Node TypeScript stripping experimental warning. |
| node scripts/supergateway-compat.mjs | PASS: pinned real Supergateway 4.5.0 + synthetic STDIO + Rust verifier missing/wrong auth, initialize, initialized, first-page discovery |
| legacy-electron npm test | PASS: 13/13 local synthetic tests |
| Cargo.lock external package version/checksum comparison with alpha.1 | PASS: 0 added/removed/changed external versions; sha2 was already locked, now explicit core dependency. |

New tests include explicit digest/inventory and exact pinned package version, wrong IP/port/PID/wildcard/duplicate listener and established tuple, cancellation, cleanup timeout retention, stale generation, no valid-token send after known ownership loss, successful local verification with hidden public endpoint, and HTTP stage-preserving timeout. Windows source fixtures for normal stop and controller crash compile under cross-target lint, but runtime evidence is absent.

Outstanding: Windows-native build/runtime (including test fixtures, WebView2 and Credential Manager), trusted immutable sidecar manifest, verified-socket HTTP transport integration, actual public Cloudflare fault reproduction, production bridge lifecycle and Muse read-only acceptance, runtime footprint, signing, security/dependency review and publication approval. Do not deploy alpha.2 as the real bridge.

No production bridge interruption, game operations, real endpoint, credentials, Git initialization/commit/push or installer release occurred.
