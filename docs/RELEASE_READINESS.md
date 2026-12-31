# Release readiness — 0.3.0-alpha.2

Status: private release candidate. No remote repository has been configured and no publication is authorized. The owner approved MIT for project-authored code.

## Security review

2026-12-27, Windows x64. The locked Cargo Windows-target metadata returned 274 registry packages. An OSV querybatch against all 274 exact crate name/version pairs returned 274 results with zero reported advisories. npm audit for the native frontend returned zero vulnerabilities. These database results are point-in-time and do not prove absence of vulnerabilities.

The frozen Electron reference has zero findings in its production npm graph, but its full development graph reports eight findings (seven moderate, one high), including minimatch, semver and tar advisory chains. It is excluded from the native runtime and installer. Do not build or distribute the legacy installer without remediation.

Reviewed the native permission boundary, session expiry and admission, bearer checks, loopback/Host/Origin validation, strict CSP and navigation rules, Windows Job Object process ownership, pinned executable checks, credential storage and clipboard lease behavior. Tests cover missing/wrong bearer rejection, rotated token rejection, session limit/expiry, unapproved tool denial, concurrent admission and crash cleanup. Full access grants game-changing operations to anyone who possesses the active bearer. Same-user malware, compromised clients, provider infrastructure and OS-level attacks remain outside the verified boundary.

Tracked files and all 17 pre-release-preparation commits were inspected using focused patterns for live tunnel URLs, private keys, common GitHub token prefixes, token assignments and user-profile paths; no credential-like matches were found except known example/fixture URLs. No sensitive-extension files or built executables were tracked. Git identity was the local project identity. Pattern checks are limited and are not independent secret-scanner certification.

## Licensing

MIT is approved for project-authored code. The Windows Cargo inventory and notice text are included in the separate notice file. See [component review](THIRD_PARTY.md). No proprietary Roblox software is bundled. Cloudflared is retrieved from its official pinned release.

## Installer acceptance

The current Windows host has an existing Muse Bridge installation. MSI administrative extraction succeeded and the extracted executable SHA-256 matched the original release executable. A clean Windows VM is unavailable; VirtualBox has no Windows guest and Windows Sandbox is unavailable. The owner approved host testing and deferral of the clean VM. Full clean Windows 10/11 installation, removal and prerequisite installation remain open gates. A host upgrade is not a clean-system test.

Final host installer checks after adding MIT and third-party resources: owner-approved current-user NSIS silent upgrade exited 0. Installed executable SHA-256 matched the release, both license files were present, and the existing Credential Manager entry remained present. The installed app opened a responsive window and closed normally. MSI administrative extraction exited 0; executable and both notice files matched by SHA-256, and the extracted desktop launched and closed normally. The existing installation was retained; MSI machine-wide installation and final uninstall were not performed.

## Public release gates

- [x] Owner-approved project license and third-party inventory.
- [x] Native dependency advisory checks, code review and scoped secret-pattern audit.
- [x] Owner-operated Muse MCP compatibility and persistent token reconnect.
- [x] Synthetic five-minute local soak, 290 authenticated cycles; real read-only HTTPS test.
- [ ] Verify clean Windows 10/11 standard-user installation, WebView2 bootstrapper, uninstall and upgrade.
- [ ] Extended public soak and network interruption tests.
- [ ] Establish private vulnerability reporting contact and final third-party redistribution review.
- [ ] Publish checksummed unsigned alpha artifacts only after explicit owner approval; signed distribution is pending.

The candidate can be prepared locally for community review. Remaining items must be disclosed for an alpha release and must not be represented as completed stable-release acceptance.
