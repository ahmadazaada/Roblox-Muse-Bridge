# Changelog

## Unreleased — Connection stability

- Keep initialized MCP sessions across idle periods, expire abandoned handshakes, and reclaim idle sessions only under bounded capacity pressure.
- Allow slow HTTP tool responses up to 120 seconds while bounding header reads to 10 seconds.
- Distinguish bridge availability from historical public client activity and expose transient health codes and the last public MCP HTTP response status without credentials or payloads.
- Refine the light theme with a consistent green accent and higher-contrast controls.

## 0.3.0-alpha.2 — Public release candidate

- Native Rust gateway with temporary authenticated Quick Tunnel and verified Cloudflared preparation.
- Automatic and persistent Windows Credential Manager authentication, explicit rotation/deletion, and clipboard cleanup.
- MCP 2025-11-25 negotiation, Read-only and confirmed Full access permissions, and 50-tool Studio discovery in owner acceptance.
- Single-instance ownership, bounded connection retries, concurrent tool admission, and process cleanup.
- Indonesian/English interface, theme persistence and connection timing.
- NSIS and MSI release candidates, MIT project license, third-party notices and security audit documentation.

## Unreleased — M4 temporary public bridge
- Added owned Quick Tunnel launch, pinned dependency preparation, staged public verification and bounded retry with stable candidate hostname.
- Added authenticated MCP sessions, initialize/initialized state, session DELETE, read-only public call verification and expiry.
- Added one-click public/local workflow, explicit address and token copy, theme controls and isolated Windows installer configuration.
- Recorded DNS propagation failures and matched idle shell measurements on Windows.

## Unreleased — M3 local bridge
- Added native read-only MCP discovery and a restricted list_roblox_studios call over authenticated loopback.
- Launch verified StudioMCP directly with an isolated environment, explicit stdio handles and atomic Windows job assignment.
- Added bilingual local connection controls, cancellation, cleanup and explicit session token copy.
- Added pinned Cloudflared download and cache verification. Public tunnel launch remains disabled.
- Removed Windows Supergateway execution from regular verification. Retained the legacy reference and Linux compatibility fixture.

## Unreleased — Windows M2 verification
- Resolve shell and diagnostic binaries via Cargo metadata, including custom target directories.
- Verify each local MCP connection against the Windows Job Object root before sending HTTP. Exercise the pinned gateway against synthetic stdio and test session credential rotation.
- Omit Electron development dependencies from fixture installs. Record native results and outstanding production gates in [Windows verification](docs/VERIFICATION_WINDOWS_M2.md).

## 0.3.0-alpha.2 (2026-12-27) — M2 ownership checkpoint
- Added atomic Win32 Job Object ownership, explicit environment/argv, process-tree accounting and cooperative cleanup.
- Added IPv4/IPv6 listener verification and exact server-side established TCP tuple check, with no application data sent before socket ownership proof.
- Added SHA-256 explicit executable and bundle inventory checks, pinning Supergateway 4.5.0 and rejecting extra/missing/changed files.
- Added bounded local fixture supervisor with cancellation, generation checks and cleanup lockout.
- Added Windows runtime tests for owned root/descendant stop and controller crash; cross-target compiled but not run in Linux.
- No public connection launch, real credential transport, bundled trusted runtime or Windows acceptance claimed.

## 0.3.0-alpha.1 (2026-12-27) — migration checkpoint
- Added Rust 2024 portable core with typed safe endpoints, bounded line framing and strict announcement/registration parsing.
- Added state contract, verification gates, scoped Windows Credential Manager interface and structured redacted diagnostics.
- Added HTTP auth rejection checks, JSON/SSE limits, session/protocol headers and read-only first-page tool discovery.
- Added bilingual local Tauri preflight shell and dependency-free frontend build with no public exposure.
- Added local mock and pinned Supergateway compatibility checks, Windows scripts and draft CI.
- Preserved the legacy Electron snapshot. No live Windows runtime, public tunnel, release, or performance claims.
