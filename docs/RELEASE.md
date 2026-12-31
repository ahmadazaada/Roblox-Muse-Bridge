# GitHub and community release plan

Private development first. The owner wants to publish and share a community build, but the migration branch is local only.

- Check Git status and owner repository identity. Keep legacy baseline, make a feature branch for migration and meaningful commits. Never overwrite the active Windows source or uncommitted work. No push/publication without owner approval.
- Root README: project purpose, architecture, Windows support/prerequisites, install/build, quick-start, manual Muse configuration, screenshots of NONSECRET UI, troubleshooting, limits, contribution.
- CONTRIBUTING, CHANGELOG, SECURITY, issue templates (repro steps, app and OS version, sanitized diagnostics; no keys or live endpoints), code of conduct if owner chooses.
- License: the owner approved MIT for project-authored code. Review [third-party notices](THIRD_PARTY.md), preserve applicable licenses, and distribute the accompanying notice inventory. Bundle binaries only after provenance, checksum and update-path review.
- Git ignore credentials, .env, logs, app data, keys, Cloudflare configs, local overrides, temporary manifests, node_modules, target, dist, binaries. Commit lockfiles and documented safe examples. Search for secrets and owner-specific project identifiers before public release.
- GitHub Actions: pinned action versions, minimal permissions, Windows x64 runner, locked dependency install, format/lint/test, build artifacts, checksums, dependency audit/SBOM where feasible. Do not embed secrets in artifact or logs. Publish release only from explicit approved tag workflow. Do not assume a CI compile proves Windows runtime behavior.
- Build and test unsigned local artifact first; signing/certificate and notarization where applicable after owner approval. Document SmartScreen and distribution provenance without recommending bypassing protection.
- Quick Tunnel is temporary, service-controlled and may not be appropriate for sustained production usage. Document Named Tunnel as optional, not automatic/guaranteed. Explain public endpoint privilege and no automatic Muse connector registration. No claims of affiliation or endorsement from Roblox/Muse/Cloudflare.
- Publish release notes clearly stating what is tested and what is unverified. If security findings remain, triage and resolve before public release.
