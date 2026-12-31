# Source audit (original 0.1.0)
Reviewed all six ZIP entries before editing. Handoff is context, not source evidence.
- Critical: main.js loadSettings/saveSettings persist apiKey in clear JSON, get-data returns it unconditionally, renderer stores it in DOM. Rotation can desynchronize an active gateway.
- Critical: nested Windows cmd/npx/stdio quoting interpolates selected path; no command argument validation. Default Cloudflare path uses duplicate backslashes.
- Critical: start-tunnel may expose an unrelated listener on port 8000; no preflight, auth checks or local/public JSON-RPC probes.
- High: gateway/tunnel state reports active immediately on spawn; tunnel URL parser works on chunks and can advertise URL before registration. No recovery, no stale URL clearing.
- High: child spawn errors unhandled; taskkill is fire-and-forget, refs cleared before exit; stale child callbacks can overwrite newer state. Quit does not await cleanup.
- High: no single instance, no IPC sender validation, unrestricted openExternal and arbitrary settings mutation, no CSP.
- Medium: unbounded raw logs, no readiness checks for Roblox Studio, two start buttons, no README, floating dependencies, no binary distribution plan.
## Plan
Use bundled pinned Supergateway, Electron node mode, Windows job helper, fixed batch launcher, strict preflight and auth/initialize probes, bounded recovery, DPAPI token storage, narrow IPC, existing UI with one Connect button, automated mock tests and Windows acceptance instructions. Do not modify Roblox content.
