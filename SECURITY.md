# Security policy

Roblox Muse Bridge is alpha software. Use it with a trusted client and an intended Roblox Studio project.

## Permission model

- Read-only is the default and permits only list_roblox_studios. Full access exposes the verified backend's discovered tools and requires confirmation per connection. A bearer holder can change games in this mode. Disconnect before changing access mode.
- Windows Credential Manager stores persistent tokens for the current Windows user. Automatic tokens use OS randomness. Rotate or delete persistent credentials explicitly when disconnected. Same-user malware and administrators are outside this boundary.
- The gateway binds loopback only, rejects unexpected Host or Origin, duplicate authorization headers and invalid bearer tokens. HTTP clients cannot supply arbitrary executable paths or RPC methods. Session IDs expire, concurrent backend calls are rejected, and request sizes are bounded.
- Cloudflared and StudioMCP are provenance-checked; child processes are owned by Windows Job Objects. The backend receives a restricted environment. Public endpoints are published after certificate-validated TLS and authenticated MCP verification.
- Quick Tunnel resolution uses the Windows resolver first, then a fresh Windows query and Cloudflare DNS-over-HTTPS for the generated public hostname if needed. Resolved addresses are scoped to that host, and HTTPS certificate validation remains mandatory.
- Connect and periodic health checks do not invoke modifying Roblox tools. Authentication and discovery failures fail closed. Public connections remain open until Disconnect, application exit or connectivity loss; individual idle MCP sessions expire after 30 minutes.
- Explicit clipboard copies are cleared after 30 seconds or Disconnect if contents still match. Clipboard history or third-party clipboard managers may retain copies.
- Muse credentials are host-bound. Do not share tokens in chat, URLs, diagnostics or screenshots. Disconnect stops the tunnel while saved persistent tokens remain stored.

## Reporting a vulnerability

Use a private channel agreed with the project owner. Provide sanitized reproduction steps, app version, Windows version, stage codes and timings. Do not publish credentials, live hostnames, account names, project identifiers, raw MCP responses or unpublished content. A private reporting contact must be published before accepting external security reports.

## Scope of verification

See [release readiness](docs/RELEASE_READINESS.md) for audit results, outstanding limitations and clean-system testing status. The historical Electron implementation is outside the supported native release and is not bundled.
