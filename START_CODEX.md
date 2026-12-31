# Copy this prompt into Codex local after opening the extracted folder

Read AGENTS.md, README.md, and all docs/ files completely. Inspect the legacy-electron source files, tests, package lock, existing Git status, and available Windows tools. You are the senior Rust/Windows desktop engineer taking ownership of this project.

The owner wants a genuinely lighter, polished open-source Roblox Muse Bridge, not a cosmetic Electron reskin. Build the v0.3.0 migration in Rust + Tauri, using a small, distinct TypeScript/CSS frontend. Retain Supergateway 4.5.0 as the initial compatibility layer. Do not remove the working legacy fallback or mutate the Roblox game.

First produce a short engineering audit and a concrete phased implementation plan. Reproduce the public Cloudflare verification instability, capture sanitized causal errors and precise stage timings, and distinguish registration, DNS, TLS, HTTP auth, JSON-RPC initialize, and tools/list. Fix reliability before adding UI refinements. Do not assume a root cause just because a manual tunnel worked.

Then implement incrementally with tests and actual Windows builds. Prefer native owned-process lifecycle, DPAPI/Windows Credential Manager, bounded recovery, a secure local-only gateway, and one-click UX. Provide a repeatable dev/build workflow and prepare GitHub CI and release documentation. Verify UI at actual Windows sizes and accessibility.

Do not publish anything or claim readiness until Windows acceptance passes. No secrets, owner-specific logs, game details or live endpoints in Git. Keep all Roblox operations read-only during validation. Ask me before changes that can interrupt an active production bridge or start public distribution.

Begin now with the audit, environment check, and milestone plan. Use the existing source as a compatibility reference. Record what has and has not been tested.

## Checkpoint continuation
The 0.3.0-alpha.1 source migration is now present. Use NEXT_WINDOWS.md and docs/VERIFICATION_2026-12-27.md for the actual current state rather than restarting. Live Windows reproduction and Windows native runtime remain required. Do not publish or open a public tunnel until the ownership/authentication gates pass.

## M2 checkpoint
The current source is v0.3.0-alpha.2. Read docs/M2_OWNERSHIP.md and docs/VERIFICATION_M2_2026-12-27.md. Do not reimplement the existing owner and listener primitives; validate them on Windows and complete transport integration.
