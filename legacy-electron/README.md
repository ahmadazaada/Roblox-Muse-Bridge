# Roblox Muse Bridge 0.2.0 — Windows MVP candidate

**Historical reference only.** The current supported release is the native Rust/Tauri bridge at the repository root. This frozen Electron development dependency graph has known security advisories and is not included in the current Windows packages. See the root release readiness report.

**Not production-ready until Windows acceptance passes.** This revision is based on the supplied six-file prototype. No Roblox game content was modified.

## Quick start (your Windows 10/11 x64 environment)
1. Extract this source ZIP to a local folder. Open PowerShell 5.1 in the extracted `RobloxMuseBridge` directory.
2. Keep your installed Node.js 24.x (handoff: 24.22.1). Build requires Node/npm, internet access to npm/Electron build downloads, .NET Framework 4.8 x64 compiler (normally present on Windows 10/11), and write access to the directory. Runtime packaged app embeds Electron and Supergateway; no separate Node or npx download should be required.
3. Run:
   ```powershell
   npm.cmd ci
   npm.cmd test
   npm.cmd start
   ```
   npm test binds port 8000 temporarily; stop your existing manual gateway first. It will refuse to run the integration test if the port is occupied.
4. Open Roblox Studio and the intended project. The app detects RobloxStudioBeta.exe; this is a process check, not proof of an active place/plugin. The default launcher is `%LOCALAPPDATA%\Roblox\mcp.bat`. If needed, select the trusted official launcher using **Pilih**. The app also looks beside a packaged portable EXE and then in `D:\RobloxMCPBridge\cloudflared.exe`. Select a trusted, official Cloudflare executable if not found. There is no automatic binary download. Verify your binary with the official release checksum where available (PowerShell: `Get-FileHash -Algorithm SHA256 <path>`); do not run unknown binaries.
5. Stop your old manual Supergateway / Cloudflare session using its own terminal (Ctrl+C). The app never kills a listener merely because it occupies port 8000.
6. Click **Connect**. Local verification requires 401/403 for missing and wrong tokens, HTTP 200 with valid JSON-RPC initialize from RobloxStudio, and a read-only tools/list result containing list_roblox_studios. It then starts the Quick Tunnel, waits for registration and repeats the checks through HTTPS. Only then is the URL displayed.
7. Paste URL and token using **Salin** / **Salin token** into Muse Connector manually. This app cannot configure Muse automatically. Never paste the token into chat or share it. The clipboard is cleared after 60 seconds if it still contains the token (clipboard history/sync is outside app control). Tool discovery is not an authorization allowlist; clients possessing the token may access powerful tools, subject to Roblox/Muse permissions.
8. **Stop** or close the app to shut down the managed tunnel and gateway. Quick Tunnel hostnames can change on reconnect, so reconfigure Muse.

## Build portable EXE (Windows x64)
From this source folder on Windows, with dependencies installed:
```powershell
npm.cmd ci
npm.cmd test
node scripts/build-helper.js
powershell.exe -NoProfile -File scripts/windows-smoke.ps1
npm.cmd run dist
```
Expected output: `dist\Roblox-Muse-Bridge-0.2.0-x64.exe`. Do not call it a verified release until the checklist below passes. The build compiles the native JobRunner helper with the installed .NET Framework C# compiler; if it fails, check the .NET Framework 4.8 installation and compiler path. No administrator privileges should be necessary for normal operation. Unsigned builds may trigger SmartScreen; sign and validate releases before distribution. Windows packaging, Electron runtime, and Windows 10/11 compatibility are not verified in the Linux workspace.

Optional: place your official verified `cloudflared.exe` in `resources\` before building to package it. You are responsible for provenance, redistribution terms and updates; this source ZIP does not include third-party executables. Otherwise, users can choose the executable or place it beside the portable app. The portable package is self-extracting and stores settings in the Windows user's Electron app data directory; it is not a zero-footprint portable configuration.

## Security / limits
- Token is generated with 32 random bytes, encrypted at rest via Electron safeStorage (Windows DPAPI), and only copied on explicit request. If DPAPI is unavailable the app refuses to start the bridge. No plaintext fallback, no token in renderer state. Old prototype `apiKey` field is removed from settings and a fresh token generated; existing external gateway-key.txt is not imported or deleted. Old backups/files may still contain the old secret. Rotation requires Stop and updating Muse.
- Supergateway is pinned to 4.5.0 with locked transitive dependencies. It binds 127.0.0.1:8000, no permissive CORS enabled. The gateway token is passed only in the gateway process environment, then cleared by the MCP batch wrapper. Local processes running as the same Windows user, administrators, clipboard managers or compromised dependencies are outside the credential protection boundary. Cloudflare terminates TLS and the public URL is Internet-reachable; the token grants privileged access.
- JobRunner uses a Windows Job Object (KILL_ON_JOB_CLOSE), creates the child suspended, assigns it before resuming, and closes the job on parent pipe EOF or root exit. No PID-based arbitrary taskkill. Assignment failure stops the suspended process and fails closed. Windows-specific behavior must be validated, including abrupt termination, Windows security restrictions, and the small create/assign window. Do not use untrusted batch files/executables.
- Local startup and tunnel checks use timeouts, no redirects, strict endpoint and identity checks, JSON/SSE parsing, and capped response sizes. One tools/list page is checked, not tool execution or complete inventory. Periodic initialize checks detect broken paths; there can be a detection delay and in-flight startup/recovery retries. Studio process detection and tool listing do not prove the target place is open. Confirm with Muse read-only tools.
- Tunnel recovery has bounded exponential delays; after sustained healthy checks, retry budget resets. Closing or Stop cancels retries. Quick Tunnels have changing URLs and external service limitations. If a Cloudflare config or firewall blocks Quick Tunnels, check official Cloudflare troubleshooting rather than disabling security controls.
- Diagnostics are a capped in-memory history of fixed events and sanitized app errors; raw stdout/stderr (including Roblox payloads) are not saved. No telemetry or crash reporter is configured. DPAPI settings persist; uninstall by stopping app, removing executable, and optionally removing its userData folder after deciding whether you want to discard settings/token.
- Browser renderer uses context isolation, sandbox, restrictive CSP, sender/frame IPC checks, no external navigation. This is not a comprehensive security audit or penetration test.

## Windows acceptance checklist (NOT executed here)
- [ ] Run `npm.cmd ci`, `npm.cmd test`, native smoke test, and build on Windows.
- [ ] Test default MCP path and trusted launcher path containing spaces, parentheses, ampersand, percent and non-ASCII characters. Verify no extra consoles open and Roblox MCP receives stdio correctly.
- [ ] Verify persisted settings JSON contains encryptedToken only, no plaintext apiKey, and token copy works after restarting app. Stop, rotate, Connect; old token rejected. Do not paste token into diagnostic reports.
- [ ] Open the existing Roblox project. Connect; observe local and public auth/initialize/tools-list success, then configure Muse and run list_roblox_studios/get_studio_state only. Verify exact project and place ID. No writes.
- [ ] Occupy port 8000 using a known test listener, click Connect, confirm conflict reported and test listener still alive. Stop listener manually.
- [ ] Click Connect several times rapidly, Stop during startup, Stop while connected, repeat 20 times. Confirm no orphaned job helper/gateway/MCP/cloudflared descendants, unrelated Studio/processes remain open.
- [ ] Kill only the app's tunnel from Task Manager (identify using app process tree); verify reconnect, URL update and Muse manual update warning. Disconnect/reconnect network; confirm bounded recovery and correctly cleared URL on failure.
- [ ] Close app normally, then repeat with abrupt termination from Task Manager; verify managed descendants are gone using task manager/process explorer. Check job assignment under normal Windows security policy.
- [ ] Test portable EXE on Windows 10/11 x64 with Studio/Roblox MCP and verified cloudflared, but no standalone Node/npm; test extraction path with spaces. Confirm no admin prompts and normal startup/stop. Inspect signed binary and repeat on clean VM before release.
- [ ] Read diagnostics and confirm no raw tokens, authorization headers, or Roblox payloads. Test a wrong token and unauthorized request from Muse or local test harness; 401/403 expected.

See AUDIT.md and TEST_REPORT.md for exact evidence and outstanding work.
