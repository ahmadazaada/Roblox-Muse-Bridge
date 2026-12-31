# Roblox Muse Bridge

Windows desktop bridge for connecting Roblox Studio MCP to Muse via a native Rust gateway and a temporary HTTPS Cloudflare Quick Tunnel. Alpha software for development and testing.

## Install and connect

1. Install the Windows x64 NSIS package (recommended for current-user installation), or use the MSI if suitable for your deployment. WebView2 is required; the installer can download its bootstrapper. The standalone executable requires WebView2 to be installed.
2. Open Roblox Studio and the intended project, then open Muse Bridge.
3. Confirm full access for each connection. Token holders can run all discovered tools and modify your game.
4. Under Authentication settings, select **Automatic** for a fresh session token or **Manual / Persistent** to reuse a token stored in Windows Credential Manager.
5. Click **Connect**. Cloudflared is prepared automatically; the HTTPS address appears after authenticated MCP verification.
6. Copy the endpoint to Muse and enter the token in its secure API key field using Bearer authentication. Use Streamable HTTP. Never paste the token into chat.
7. Click **Disconnect** when finished. The listener, tunnel and owned processes stop. A persistent token remains saved until explicitly rotated or deleted.

Quick Tunnel hostnames change at reconnect. Muse may require re-entering the same persistent token because credentials are host-bound. No Cloudflare account or custom domain is required. Local-only mode is available under settings.

## Separate Studio windows

Under Settings, choose **Open new Studio** to launch a verified Studio start page without closing an existing place. Wait for the new window to register, then use list_roblox_studios and explicitly select its studio_id for list_place or open_place. Studio permits one place per instance. The button checks the pinned Studio executable beside StudioMCP. If verification fails after an update, open Studio manually. The new window belongs to the user and stays open after disconnect. With multiple Studio windows, disable automatic viewport recovery before connecting.

## Automatic viewport recovery

Before connecting, enable **Show minimized Studio for screen captures** in Settings. This opt-in setting persists locally. A permitted screen_capture request restores the single matching Studio window, waits about 850 ms after restoration and minimizes it again after the backend replies. A 30-second watchdog limits exposure if the backend stalls. Restoration can interrupt focus. Multiple matching windows cause the capture to fail safely. The delay does not guarantee a rendered frame.

## Tested scope and limitations

- Windows x64 host, native Rust/Tauri/WebView2, no Node.js or Rust required at runtime.
- Muse MCP 2025-11-25 initialize, tools/list and list_roblox_studios succeeded over HTTPS. The owner reported discovery of 50 tools and successful screenshot use in Full access. Individual tool execution has not been independently verified.
- Public connections remain open until Disconnect, application exit or loss of connectivity. Quick Tunnel DNS can take nearly 100 seconds. Clean Windows 10/11 VM and multi-hour soak remain pending.
- StudioMCP is verified against a pinned SHA-256 digest. Studio updates may require a reviewed pin update.
- Unsigned alpha packages require review of the accompanying checksums and [security guidance](SECURITY.md).

## Build from source

Install the official Rustup MSVC toolchain, Visual Studio Build Tools with Desktop C++ and Windows SDK, Node.js 24 and WebView2. See [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

```powershell
npm ci --ignore-scripts
npm run build
npm test
cargo fmt --all -- --check
cargo clippy --locked -p bridge-core --all-targets -- -D warnings
cargo test --locked -p bridge-core
cargo build --locked --release -p roblox-muse-bridge
npm run bundle:windows -- --bundles nsis,msi
```

Use CARGO_TARGET_DIR to choose a build directory. The Rust toolchain is pinned in rust-toolchain.toml. The static frontend has no npm runtime dependencies. See [Windows verification](docs/VERIFICATION_WINDOWS_M4.md), [acceptance checklist](docs/ACCEPTANCE.md) and [release readiness](docs/RELEASE_READINESS.md).

## Repository

- crates/bridge-core — native MCP gateway, process ownership, credentials, protocol and dependency verification.
- src-tauri — Windows desktop shell and connection lifecycle.
- src — bilingual frontend.
- scripts — build and development checks.
- legacy-electron — historical reference only, excluded from the native release. Its development dependencies have known advisories.

Project-authored code is licensed under [MIT](LICENSE). See [third-party notices](THIRD_PARTY_NOTICES.txt) and [component licensing](docs/THIRD_PARTY.md). This project is independent of Roblox, Muse and Cloudflare.
