# UI/UX design brief

Objective: a compact, professional Windows developer utility with an original identity and clear operational guidance. No imitation of proprietary interfaces. No generic AI-dashboard look.

Design direction: restrained charcoal/slate dark theme, optional coherent light theme/system preference, subtle 1px dividers, green only for genuinely verified success, amber for degraded state, red for actionable failures. Segoe UI/system typography and monospace for technical values. Use an original small app mark; use a clear icon family sparingly and review permissions/licensing. No decorative gradient stacks, repeated cards, filler badges, oversized hero copy, fake charts, gratuitous motion, or random numbering.

## Primary window
- Default roughly 800×650 logical pixels, resizable (minimum usable ~640×500), gracefully scroll on constrained layouts and high DPI.
- Header: app name and concise status/stop; optional native window chrome. Simple left rail or tabs only if helpful: Connection, Logs, Settings, About. Main screen gets most space.
- Connection centerpiece: state status with clear next step, single prominent Connect or Stop action. Stages: Roblox Studio process, local MCP verified, tunnel registered, public MCP verified. Tool count label means discovered, not permitted. Keep status meaningful while reconnecting.
- Endpoint: read-only current verified URL with copy; disabled when stale/unverified. URL change notification persists until acknowledged; explain update Muse manually.
- Token: never put real token in normal UI state or screenshots. Explicit copy; timed clipboard clear if still same value; rotate with confirmation/stop and warning to update connector.
- Steady-state: small elapsed uptime / tunnel type / endpoint status if verified. No fabricated progress percentages.
- Recent activity: bounded, timestamped stage events; full logs accessible; filter/export redacted diagnostics. No raw secrets or Roblox payloads.
- Settings: dependency paths and detection results; trusted browse; port conflict help; language; connection mode. Quick Tunnel default for first-use with temporary-host warning. Named Tunnel optional later.
- Setup experience: validate prerequisites; contextual actions, no giant wizard unless necessary. First-run users understand Roblox Studio must be open, cloudflared provenance, and Muse copy/paste.
- Errors: one primary message, concrete action, expandable safe diagnostic code/stage. Avoid vague "failed" only. Don't instruct disabling security.

## Accessibility and validation
Test keyboard navigation, tab order, focus indicators, contrast, text scaling, high DPI, screen reader labels, responsive resize, long paths and long hostnames. Buttons disabled with explanations where appropriate; actions functional. Keep Indonesian and English strings in locale dictionaries. No secret screenshot requirement; ordinary non-secret UI should be shareable. Verify rendered Windows screenshots, not just HTML inspection.
