# M2 ownership checkpoint

v0.3.0-alpha.2 implements development primitives for the Windows-only process lifecycle. It is **not yet a runnable local/public bridge**. The Tauri preflight shell remains unprivileged with no Connect command exposed.

## Atomic process ownership
- Require absolute executable path and an independently supplied SHA-256 digest. Reject reparse points and invalid paths; keep the verified executable read handle open with restrictive sharing on Windows.
- Create a new unnamed, non-inheritable Windows Job Object with KILL_ON_JOB_CLOSE. Assign the job via PROC_THREAD_ATTRIBUTE_JOB_LIST during CreateProcessW, using CREATE_SUSPENDED. Check IsProcessInJob on the newly created root handle before ResumeThread. No fallback to unsafe post-start assignment; nested job restrictions fail closed.
- No shell or handle inheritance. Explicit Unicode argv quoting and environment block; never pass a real bearer token as an argument. No auto-downloading executable files.
- Terminate only the owned job, and confirm ActiveProcesses=0 plus root exited. The supervisor polls within a deadline, retains the owner on cleanup failure, and rejects a new generation until confirmed. Job-handle close is crash containment, not a substitute for explicit stop verification.

## Listener and connected socket
1. Query both IPv4 and IPv6 TCP listener tables using bounded, aligned buffers. The only acceptable matching listener is one root-owned IPv4 127.0.0.1 row on the expected port. No wildcard or unrelated process. Root liveness is checked before and after the snapshot; the process handle remains open.
2. For a stronger transport primitive, connect only to that fixed loopback address and query the **server-side established connection tuple** with the actual local ephemeral client port. Require one matching tuple owned by the live root. Return that same connected socket without reconnect or application bytes sent beforehand. The wrapper retains a borrow of the job and bounded IO timeouts.
3. The Windows supervisor uses the same tuple check on an async loopback socket. Hyper HTTP/1 sends a single request over that socket without a pool or reconnect. Each authentication probe, initialization, discovery and optional session DELETE requires a fresh proof. The standalone diagnostic and mock owners still use reqwest. Restrict these paths to operator diagnostics and synthetic fixtures.

## Provenance
`VerifiedExecutable` checks expected independent SHA-256. `verify_bundle` requires an inventory matching every file (no extra/missing/mutated/reparse entries), including Supergateway package manifest and dist entry, and verifies exact package version 4.5.0. The inventory must come from a separately trusted release process, not from hashing an arbitrary download and calling it trusted. This is an offline byte check, not a signature, dependency security approval or immutable staging implementation. Trusted pinned Node distribution/complete module tree, licensing, and stable staging through launch are still required. No binaries are bundled.

## Local fixture supervisor
Generation-safe lifecycle, bounded listener readiness, explicit cooperative watch cancellation, request stage-preserving timeouts, and cleanup accounting. A failed check cannot mark a public endpoint verified. If cleanup fails, the retained owner blocks attachment. Supervisor is a development library building block, not wired to Tauri commands. Keep the supervisor task alive until stop confirmation, and run synchronous native operations off the UI thread. Actual reconnect/periodic liveness and tunnel orchestration remain future work.

## Windows runtime fixtures
```powershell
cargo test --locked -p bridge-core --test windows_job
```
The normal stop and crash tests passed on Windows. They check root listener ownership, connected tuple proof, rejection of unrelated and descendant listeners, tree cleanup and unrelated listener survival. The separate owned Supergateway fixture runs through `scripts/windows-verify.ps1`. See [Windows results](VERIFICATION_WINDOWS_M2.md). Never invoke the ignored child entry directly.

## References
- https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-updateprocthreadattribute — job-list attribute on Windows 10+.
- https://learn.microsoft.com/windows/win32/procthread/job-objects — limits, descendant job ownership, kill-on-close.
- https://learn.microsoft.com/en-us/windows/win32/api/jobapi2/nf-jobapi2-queryinformationjobobject — accounting.
- https://learn.microsoft.com/en-us/windows/win32/api/tcpmib/ns-tcpmib-mib_tcptable_owner_pid — IPv4 owner PID table and row bounds.
