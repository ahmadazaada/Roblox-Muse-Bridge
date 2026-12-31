# Roblox Muse Bridge

Connect Muse to a Roblox Studio project on Windows. The desktop app runs a local Model Context Protocol (MCP) gateway and gives Muse a temporary HTTPS address. You copy that address and a token into Muse to connect.

**Windows x64 · Alpha 0.3.0-alpha.2 · English and Indonesian**

[Build from source](#build-from-source) · [Connect Muse](#connect-muse) · [Troubleshooting](#troubleshooting) · [Security](SECURITY.md)

> **Full access can change your game.** Anyone with the endpoint and token can call the tools Studio exposes, including tools that edit your project or execute code. Use a trusted client and keep the token out of chats, screenshots and issue reports.

## Build from source

This repository currently provides source code. To build the Windows app, install [Rust with the MSVC toolchain](https://rustup.rs/), Visual Studio Build Tools with **Desktop development with C++** and a Windows SDK, WebView2 and Node.js 24. See the [Tauri setup guide](https://v2.tauri.app/start/prerequisites/) for details.

Run these commands in PowerShell from the repository root.

~~~powershell
npm ci --ignore-scripts
npm run build
cargo build --locked --release -p roblox-muse-bridge
~~~

Open the executable in the Cargo release directory (normally **target/release**). The app needs WebView2 at runtime. Rust and Node.js are build dependencies.

To create unsigned NSIS and MSI installers, run the following after the build.

~~~powershell
npm run bundle:windows -- --bundles nsis,msi
~~~

## Connect Muse

1. Open Roblox Studio with the project you intend to use. Launch Muse Bridge.
2. In **Authentication**, choose **Automatic** for a fresh session token or **Manual / Persistent** to reuse a token saved in Windows Credential Manager.
3. Click **Connect** and review the full-access prompt. The bridge prepares Cloudflared and verifies authenticated MCP access before displaying the HTTPS address. A Quick Tunnel requires no Cloudflare account or domain.
4. In Muse, configure the connector with the following values.

   | Setting | Value |
   | --- | --- |
   | Transport | Streamable HTTP |
   | Endpoint | Full HTTPS address copied from the bridge |
   | Authentication | Bearer |
   | API key | Token copied from the bridge |

5. Start with a read-only check using **list_roblox_studios**. Confirm the intended Studio instance before allowing any edits.
6. Click **Disconnect** when finished. This stops the tunnel and gateway. A persistent token stays saved until you rotate or delete it.

For a client running on the same computer, choose **Local-only** in Settings to keep the connection on loopback.

## Troubleshooting

| Symptom | What to check |
| --- | --- |
| The address takes a while to appear | Quick Tunnel DNS took nearly 100 seconds in testing. Wait for verification to finish. |
| Muse stops connecting after a reconnect | Copy the new address into Muse. Credentials can be tied to the old hostname, so re-enter the token too. |
| Studio verification fails after an update | The bridge checks StudioMCP against a pinned SHA-256 digest. A Studio update may require a reviewed change to that pin. |
| A screenshot fails with several Studio windows open | Disable automatic viewport recovery and select the intended Studio instance explicitly. |

## Working with Studio windows

**Open new Studio** in Settings opens a separate Studio start page. The window stays open after disconnect. Use **list_roblox_studios** to find its ID and specify that **studio_id** when targeting a window.

For a single Studio window, **Show minimized Studio for screen captures** lets the bridge temporarily restore it during capture. This optional setting can interrupt focus. The bridge waits about 850 ms before capture and minimizes the window again after the response, with a 30-second watchdog. A rendered frame is not guaranteed.

## Architecture and test coverage

Muse → Cloudflare Quick Tunnel → Rust gateway on loopback → StudioMCP → Roblox Studio

The Tauri desktop app manages the connection. [bridge-core](crates/bridge-core) handles MCP, credentials and child processes. The [frontend](src) provides the bilingual interface. [legacy-electron](legacy-electron) is historical code with known dependency advisories, excluded from the native build.

Windows testing covered MCP initialization, tool discovery and **list_roblox_studios** over HTTPS. The owner reported 50 discovered tools and successful screenshots. Individual tools, clean Windows 10/11 installations and multi-hour sessions still need verification. Intermittent Muse connectivity remains under investigation.

[Windows test results](docs/VERIFICATION_WINDOWS_M4.md) · [Connection history](docs/HANDOFF.md) · [Acceptance checklist](docs/ACCEPTANCE.md) · [Release readiness](docs/RELEASE_READINESS.md)

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) and the [changelog](CHANGELOG.md). Run these checks after installing the build dependencies.

~~~powershell
npm test
cargo fmt --all -- --check
cargo clippy --locked -p bridge-core --all-targets -- -D warnings
cargo test --locked -p bridge-core
~~~

Project code is licensed under [MIT](LICENSE). See [third-party notices](THIRD_PARTY_NOTICES.txt) and [component licenses](docs/THIRD_PARTY.md). This independent project is unaffiliated with Roblox, Muse and Cloudflare.
