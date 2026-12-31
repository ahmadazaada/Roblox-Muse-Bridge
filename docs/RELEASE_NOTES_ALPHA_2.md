# Roblox Muse Bridge v0.3.0-alpha.2

**Draft GitHub pre-release notes. Publication pending owner approval.**

Roblox Muse Bridge connects Roblox Studio MCP to Muse through a native Rust/Tauri Windows desktop utility and a temporary Cloudflare Quick Tunnel.

## Highlights

- Persistent or automatic Bearer authentication with Windows Credential Manager.
- Read-only Studio detection and explicit Full access to discovered Roblox tools.
- Verified HTTPS endpoints, MCP 2025-11-25 session negotiation, bounded retry and process ownership.
- Indonesian and English interface, light/dark/system themes, one-click Connect/Disconnect.
- Windows x64 NSIS and MSI installers, plus a standalone executable with accompanying MIT license and third-party notices.

## Verification

Owner-operated Muse tests succeeded for MCP initialize, tools/list, list_roblox_studios and reconnect with the same persistent token. The owner reported discovery of 50 tools and successful screenshot use. Native synthetic tests, Windows process ownership checks and a five-minute local soak of 290 authenticated cycles passed.

The current-user NSIS upgrade and launch passed on the development host, retaining the saved credential entry. MSI extraction and payload launch passed. Both packages contain the license and dependency notices.

## Known limitations

- Quick Tunnel hostnames change. Muse may require re-entering the same persistent token for a new hostname.
- DNS propagation can take nearly 100 seconds. Public connections remain open until Disconnect, application exit or connectivity loss.
- The pinned StudioMCP digest may require review after Roblox updates.
- Clean Windows 10/11 testing and multi-hour public soak remain pending.
- These are unsigned alpha artifacts. Check the SHA256SUMS file and review the [security policy](../SECURITY.md).

Full access allows clients holding the bearer to modify game content. Choose it only for a trusted client and the intended project.

Use the NSIS installer for current-user installation; MSI remains an alternative. No Node.js, Rust, npm or manual PowerShell is required for ordinary runtime use.
