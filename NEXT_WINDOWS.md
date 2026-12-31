# Continue on the owner's Windows machine

Read [M3 verification](docs/VERIFICATION_WINDOWS_M3.md) for the current checkpoint. The native build, owned socket integration and session credential tests have run. Retain the working Electron installation and use a separate development directory.

1. Check Git status, executable identity, Rust MSVC/Node/Windows prerequisites. If this archive is not in a repo, ask owner to select the repository or consent to create a private one. Never push.
2. Run ` .\scripts\windows-verify.ps1 -LaunchUi ` (from project root). Fix actual compilation or GUI issues. Verify window at 800x650 and 640x500, keyboard, language switch, dark/light and native checks. Log actual build version/hash; no owner names or paths. CI is not proof of runtime.
3. With explicit consent, reproduce the baseline public failure on an isolated test bridge: record actual cloudflared version, registration and sanitized stage timings; run ` .\scripts\diagnose-windows.ps1 ` against the existing test session. No token/hostname in Codex conversation, copied logs or Git. Do not terminate active production bridge without approval.
4. Repeat the Windows fixtures through the verification script. Test trusted StudioMCP updates and the restricted native gateway against additional clients. Keep the Electron reference isolated from the Windows runtime.
5. Complete recovery, Windows Credential Manager round-trip/rotation, actual read-only Muse integration, footprint comparison, packaging and acceptance. Record every command and result. Owner approval required for publishing.

Suggested Codex local prompt: "Lanjutkan dari checkpoint v0.3.0-alpha.2 ini. Jalankan verifikasi Windows terlebih dahulu, tuntaskan tes M2 dan hubungkan verified socket ke transport MCP lokal sesuai AGENTS.md dan NEXT_WINDOWS.md. Jangan klaim lulus jika belum dijalankan. Jangan mengubah Roblox atau bridge produksi, meminta/publikasi token, atau push GitHub. Pakai bahasa Indonesia."
