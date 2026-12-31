//! Windows 10/11-only process-tree ownership. No PID-based termination,
//! no shell and no arbitrary command exposed to the renderer.
use crate::{
    listener::{Ownership, classify, classify_established},
    provenance::VerifiedExecutable,
};
use std::{
    ffi::{OsStr, OsString, c_void},
    io::{self, Read, Write},
    mem::{size_of, zeroed},
    net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpStream},
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::Path,
    ptr::{null, null_mut},
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{GetLastError, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT},
    System::{
        JobObjects::{
            CreateJobObjectW, IsProcessInJob, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JobObjectBasicAccountingInformation, JobObjectExtendedLimitInformation,
            QueryInformationJobObject, SetInformationJobObject, TerminateJobObject,
        },
        Threading::{
            CREATE_NO_WINDOW, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessW,
            DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT,
            InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST,
            PROC_THREAD_ATTRIBUTE_JOB_LIST, PROCESS_INFORMATION, ResumeThread, STARTUPINFOEXW,
            TerminateProcess, UpdateProcThreadAttribute, WaitForSingleObject,
        },
    },
};
use zeroize::Zeroizing;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessError {
    InvalidArgument,
    InvalidEnvironment,
    InvalidWorkingDirectory,
    JobCreate(u32),
    JobLimit(u32),
    AttributeList(u32),
    Launch(u32),
    JobMembership(u32),
    Resume(u32),
    Query(u32),
    ListenerSnapshot,
    ListenerConflict,
    SocketConnect,
    SocketOwnershipTimeout,
    RootExited,
    Terminate(u32),
    CleanupTimeout,
}
fn last_error() -> u32 {
    // SAFETY: obtains thread-local Win32 error value.
    unsafe { GetLastError() }
}
fn handle(h: &OwnedHandle) -> HANDLE {
    h.as_raw_handle().cast()
}
unsafe fn own(h: HANDLE) -> OwnedHandle {
    // SAFETY: caller supplies a unique live Win32 owned handle.
    unsafe { OwnedHandle::from_raw_handle(h.cast()) }
}

struct Attributes {
    backing: Vec<usize>,
}
impl Attributes {
    fn new(count: u32) -> Result<Self, ProcessError> {
        let mut size = 0usize;
        // SAFETY: documented size request.
        unsafe { InitializeProcThreadAttributeList(null_mut(), count, 0, &mut size) };
        if size == 0 || size > 1024 * 1024 {
            return Err(ProcessError::AttributeList(last_error()));
        }
        let mut backing = vec![0usize; size.div_ceil(size_of::<usize>())];
        // SAFETY: aligned buffer with at least size bytes, live throughout use.
        if unsafe {
            InitializeProcThreadAttributeList(backing.as_mut_ptr().cast(), count, 0, &mut size)
        } == 0
        {
            return Err(ProcessError::AttributeList(last_error()));
        }
        Ok(Self { backing })
    }
    fn raw(&mut self) -> LPPROC_THREAD_ATTRIBUTE_LIST {
        self.backing.as_mut_ptr().cast()
    }
    fn set_handles(&mut self, attribute: u32, jobs: &mut [HANDLE]) -> Result<(), ProcessError> {
        // SAFETY: jobs outlives attribute list; no previous-value pointer.
        if unsafe {
            UpdateProcThreadAttribute(
                self.raw(),
                0,
                attribute as usize,
                jobs.as_mut_ptr().cast(),
                std::mem::size_of_val(jobs),
                null_mut(),
                null_mut(),
            )
        } == 0
        {
            return Err(ProcessError::AttributeList(last_error()));
        }
        Ok(())
    }
}
impl Drop for Attributes {
    fn drop(&mut self) {
        // SAFETY: list initialized successfully, backing is still live.
        unsafe { DeleteProcThreadAttributeList(self.raw()) }
    }
}

fn wide(value: &OsStr) -> Result<Vec<u16>, ProcessError> {
    let value: Vec<u16> = value.encode_wide().collect();
    if value.contains(&0) {
        return Err(ProcessError::InvalidArgument);
    }
    Ok(value)
}
fn terminated(value: &OsStr) -> Result<Vec<u16>, ProcessError> {
    let mut v = wide(value)?;
    v.push(0);
    Ok(v)
}

/// Microsoft CRT command-line quoting; no cmd.exe, no shell interpolation.
/// All arguments including argv[0] are quoted. NUL and overlong command lines fail.
fn quote(value: &OsStr, out: &mut Vec<u16>) -> Result<(), ProcessError> {
    let chars = wide(value)?;
    out.push(b'"' as u16);
    let mut slashes = 0usize;
    for c in chars {
        if c == b'\\' as u16 {
            slashes += 1;
            continue;
        }
        if c == b'"' as u16 {
            out.extend(std::iter::repeat_n(b'\\' as u16, slashes * 2 + 1));
        } else {
            out.extend(std::iter::repeat_n(b'\\' as u16, slashes));
        }
        slashes = 0;
        out.push(c);
    }
    out.extend(std::iter::repeat_n(b'\\' as u16, slashes * 2));
    out.push(b'"' as u16);
    Ok(())
}
fn command_line(exe: &OsStr, args: &[OsString]) -> Result<Zeroizing<Vec<u16>>, ProcessError> {
    let mut out = Zeroizing::new(Vec::new());
    for (i, value) in std::iter::once(exe)
        .chain(args.iter().map(OsString::as_os_str))
        .enumerate()
    {
        if i != 0 {
            out.push(b' ' as u16);
        }
        if value.len() > 32_000 {
            return Err(ProcessError::InvalidArgument);
        }
        quote(value, &mut out)?;
        if out.len() >= 32_767 {
            return Err(ProcessError::InvalidArgument);
        }
    }
    out.push(0);
    Ok(out)
}

/// Explicit Unicode environment, never inherits NODE_OPTIONS, account tokens,
/// proxy variables, or ambient gateway secrets. Caller must select trusted values.
fn environment(entries: &[(OsString, OsString)]) -> Result<Zeroizing<Vec<u16>>, ProcessError> {
    let mut sorted = Vec::with_capacity(entries.len());
    for (key, value) in entries {
        let key = key.to_str().ok_or(ProcessError::InvalidEnvironment)?;
        if key.is_empty() || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            return Err(ProcessError::InvalidEnvironment);
        }
        sorted.push((key.to_ascii_uppercase(), key, value));
    }
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    if sorted.windows(2).any(|w| w[0].0 == w[1].0) {
        return Err(ProcessError::InvalidEnvironment);
    }
    let mut result = Zeroizing::new(Vec::new());
    for (_, key, value) in sorted {
        result.extend(key.encode_utf16());
        result.push(b'=' as u16);
        result.extend(wide(value).map_err(|_| ProcessError::InvalidEnvironment)?);
        result.push(0);
        if result.len() > 32_766 {
            return Err(ProcessError::InvalidEnvironment);
        }
    }
    // Windows empty environment is also two NUL terminators.
    if result.is_empty() {
        result.push(0);
    }
    result.push(0);
    Ok(result)
}

/// Non-inheritable, unnamed Job Object with KILL_ON_JOB_CLOSE. The executable
/// proof/read handle stays attached for the owner's entire lifetime. No public
/// launch or bridge configuration is performed by this type.
pub struct OwnedJob {
    job: OwnedHandle,
    root: OwnedHandle,
    pid: u32,
    _executable: VerifiedExecutable,
}
/// This wrapper cannot silently reconnect. Verification precedes all application
/// bytes; the borrow keeps the owning job/root handles alive.
pub struct VerifiedSocket<'a> {
    stream: TcpStream,
    _owner: &'a OwnedJob,
}
impl Read for VerifiedSocket<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.stream.read(buf)
    }
}
impl Write for VerifiedSocket<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.stream.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

impl OwnedJob {
    /// Only a digest-verified executable may be started. Do not pass secrets in
    /// argv; choose explicit environment values, never a shell command string.
    pub fn spawn(
        executable: VerifiedExecutable,
        args: &[OsString],
        cwd: &Path,
        env: &[(OsString, OsString)],
    ) -> Result<Self, ProcessError> {
        Self::launch(executable, args, cwd, env, None)
    }

    #[cfg(feature = "network")]
    pub(crate) fn spawn_stdio(
        executable: VerifiedExecutable,
        args: &[OsString],
    ) -> Result<(Self, io::PipeWriter, io::PipeReader), ProcessError> {
        let env = ["SystemRoot", "LOCALAPPDATA", "TEMP", "TMP"]
            .into_iter()
            .filter_map(|name| std::env::var_os(name).map(|value| (name.into(), value)))
            .collect::<Vec<_>>();
        Self::launch_piped(executable, args, &env, false)
    }

    #[cfg(feature = "network")]
    pub(crate) fn spawn_tunnel(
        executable: VerifiedExecutable,
        args: &[OsString],
    ) -> Result<(Self, io::PipeReader), ProcessError> {
        let dir = executable
            .path()
            .parent()
            .ok_or(ProcessError::InvalidWorkingDirectory)?;
        let mut env = vec![(
            "SystemRoot".into(),
            std::env::var_os("SystemRoot").ok_or(ProcessError::InvalidEnvironment)?,
        )];
        for key in [
            "HOME",
            "USERPROFILE",
            "APPDATA",
            "LOCALAPPDATA",
            "TEMP",
            "TMP",
        ] {
            env.push((key.into(), dir.as_os_str().into()));
        }
        let (job, _, logs) = Self::launch_piped(executable, args, &env, true)?;
        Ok((job, logs))
    }

    #[cfg(feature = "network")]
    fn launch_piped(
        executable: VerifiedExecutable,
        args: &[OsString],
        env: &[(OsString, OsString)],
        merge_error: bool,
    ) -> Result<(Self, io::PipeWriter, io::PipeReader), ProcessError> {
        use windows_sys::Win32::Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation};
        let cwd = executable
            .path()
            .parent()
            .ok_or(ProcessError::InvalidWorkingDirectory)?
            .to_owned();
        let (input, writer) = io::pipe().map_err(|_| ProcessError::InvalidArgument)?;
        let (reader, output) = io::pipe().map_err(|_| ProcessError::InvalidArgument)?;
        let error = std::fs::File::create("NUL").map_err(|_| ProcessError::InvalidArgument)?;
        let handles = [
            input.as_raw_handle(),
            output.as_raw_handle(),
            if merge_error {
                output.as_raw_handle()
            } else {
                error.as_raw_handle()
            },
        ];
        for h in handles {
            // SAFETY: only the child ends are inheritable, and only during launch.
            if unsafe { SetHandleInformation(h, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) } == 0 {
                return Err(ProcessError::Launch(last_error()));
            }
        }
        let job = Self::launch(executable, args, &cwd, env, Some(handles))?;
        Ok((job, writer, reader))
    }

    fn launch(
        executable: VerifiedExecutable,
        args: &[OsString],
        cwd: &Path,
        env: &[(OsString, OsString)],
        mut stdio: Option<[HANDLE; 3]>,
    ) -> Result<Self, ProcessError> {
        if !cwd.is_absolute() || !cwd.is_dir() || cwd.to_string_lossy().starts_with(r"\\") {
            return Err(ProcessError::InvalidWorkingDirectory);
        }
        let mut cmd = command_line(executable.path().as_os_str(), args)?;
        let exe = terminated(executable.path().as_os_str())?;
        let cwd = terminated(cwd.as_os_str())?;
        let mut env = environment(env)?;

        // SAFETY: null SECURITY_ATTRIBUTES => non-inheritable; null name => unnamed.
        let raw = unsafe { CreateJobObjectW(null(), null()) };
        if raw.is_null() {
            return Err(ProcessError::JobCreate(last_error()));
        }
        let job = unsafe { own(raw) };
        // SAFETY: plain C POD structure initialized to zero then only kill flag set.
        let mut limit: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { zeroed() };
        limit.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if unsafe {
            SetInformationJobObject(
                handle(&job),
                JobObjectExtendedLimitInformation,
                (&limit as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        } == 0
        {
            return Err(ProcessError::JobLimit(last_error()));
        }

        // Keep jobs alive until attributes are deleted; assignment occurs
        // atomically inside CreateProcessW. Unsupported/nested-job failure aborts.
        let mut jobs = [handle(&job)];
        let mut attributes = Attributes::new(1 + u32::from(stdio.is_some()))?;
        attributes.set_handles(PROC_THREAD_ATTRIBUTE_JOB_LIST, &mut jobs)?;
        let mut startup: STARTUPINFOEXW = unsafe { zeroed() };
        if let Some(handles) = stdio.as_mut() {
            use windows_sys::Win32::System::Threading::{
                PROC_THREAD_ATTRIBUTE_HANDLE_LIST, STARTF_USESTDHANDLES,
            };
            let count = if handles[1] == handles[2] { 2 } else { 3 };
            attributes.set_handles(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &mut handles[..count])?;
            startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
            startup.StartupInfo.hStdInput = handles[0];
            startup.StartupInfo.hStdOutput = handles[1];
            startup.StartupInfo.hStdError = handles[2];
        }
        startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        startup.lpAttributeList = attributes.raw();
        let mut pi: PROCESS_INFORMATION = unsafe { zeroed() };
        let flags = EXTENDED_STARTUPINFO_PRESENT
            | CREATE_SUSPENDED
            | CREATE_NO_WINDOW
            | CREATE_UNICODE_ENVIRONMENT;
        // SAFETY: all pointers stay valid, only explicitly listed handles, mutable command
        // and environment buffers, initialized STARTUPINFOEX attribute list.
        if unsafe {
            CreateProcessW(
                exe.as_ptr(),
                cmd.as_mut_ptr(),
                null(),
                null(),
                i32::from(stdio.is_some()),
                flags,
                env.as_mut_ptr().cast::<c_void>(),
                cwd.as_ptr(),
                &startup.StartupInfo,
                &mut pi,
            )
        } == 0
        {
            return Err(ProcessError::Launch(last_error()));
        }
        let root = unsafe { own(pi.hProcess) };
        let primary_thread = unsafe { own(pi.hThread) };
        drop(attributes);
        // This assertion is before resume. In the unlikely event of inconsistent
        // assignment, terminate ONLY the just-created suspended process handle.
        let mut is_member = 0;
        if unsafe { IsProcessInJob(handle(&root), handle(&job), &mut is_member) } == 0
            || is_member == 0
        {
            let code = last_error();
            unsafe { TerminateProcess(handle(&root), 1) };
            return Err(ProcessError::JobMembership(code));
        }
        if unsafe { ResumeThread(handle(&primary_thread)) } == u32::MAX {
            return Err(ProcessError::Resume(last_error()));
        }
        Ok(Self {
            job,
            root,
            pid: pi.dwProcessId,
            _executable: executable,
        })
    }

    #[cfg(feature = "network")]
    pub(crate) fn root_handle(&self) -> io::Result<OwnedHandle> {
        self.root.try_clone()
    }

    pub fn root_running(&self) -> Result<bool, ProcessError> {
        match unsafe { WaitForSingleObject(handle(&self.root), 0) } {
            WAIT_TIMEOUT => Ok(true),
            WAIT_OBJECT_0 => Ok(false),
            _ => Err(ProcessError::Query(last_error())),
        }
    }

    pub fn active_processes(&self) -> Result<u32, ProcessError> {
        let mut info: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = unsafe { zeroed() };
        if unsafe {
            QueryInformationJobObject(
                handle(&self.job),
                JobObjectBasicAccountingInformation,
                (&mut info as *mut JOBOBJECT_BASIC_ACCOUNTING_INFORMATION).cast(),
                size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
                null_mut(),
            )
        } == 0
        {
            return Err(ProcessError::Query(last_error()));
        }
        Ok(info.ActiveProcesses)
    }

    /// The root handle remains open during the check (prevents PID reuse),
    /// and root liveness is checked on both sides of the table snapshot.
    /// Never lets a wildcard, other process, or absent listener pass.
    pub fn listener(&self, port: u16) -> Result<Ownership, ProcessError> {
        if !self.root_running()? {
            return Err(ProcessError::RootExited);
        }
        let rows =
            crate::listener::windows::snapshot().map_err(|_| ProcessError::ListenerSnapshot)?;
        if !self.root_running()? {
            return Err(ProcessError::RootExited);
        }
        Ok(classify(rows, port, self.pid))
    }

    /// Establish only a fixed IPv4-loopback connection, confirm the exact
    /// server-side connected TCP tuple belongs to the live root, THEN return the
    /// same stream. This method sends no application data before verification.
    pub fn connect_verified(
        &self,
        port: u16,
        budget: Duration,
    ) -> Result<VerifiedSocket<'_>, ProcessError> {
        if port == 0 || self.listener(port)? != Ownership::ExactRoot {
            return Err(ProcessError::ListenerConflict);
        }
        let deadline = Instant::now() + budget.min(Duration::from_secs(5));
        let addr = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port));
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(ProcessError::SocketOwnershipTimeout);
        }
        let stream = TcpStream::connect_timeout(&addr, remaining)
            .map_err(|_| ProcessError::SocketConnect)?;
        let local = stream
            .local_addr()
            .map_err(|_| ProcessError::SocketConnect)?;
        loop {
            match self.socket_owner(local, stream.peer_addr(), addr)? {
                Ownership::Conflict => return Err(ProcessError::ListenerConflict),
                Ownership::ExactRoot => {
                    if deadline.saturating_duration_since(Instant::now()).is_zero() {
                        return Err(ProcessError::SocketOwnershipTimeout);
                    }
                    stream
                        .set_read_timeout(Some(Duration::from_secs(5)))
                        .map_err(|_| ProcessError::SocketConnect)?;
                    stream
                        .set_write_timeout(Some(Duration::from_secs(5)))
                        .map_err(|_| ProcessError::SocketConnect)?;
                    return Ok(VerifiedSocket {
                        stream,
                        _owner: self,
                    });
                }
                Ownership::Absent => {}
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(ProcessError::SocketOwnershipTimeout);
            }
            thread::sleep(remaining.min(Duration::from_millis(20)));
        }
    }

    fn socket_owner(
        &self,
        local: SocketAddr,
        peer: io::Result<SocketAddr>,
        expected: SocketAddr,
    ) -> Result<Ownership, ProcessError> {
        if local.ip() != Ipv4Addr::LOCALHOST || peer.ok() != Some(expected) {
            return Err(ProcessError::ListenerConflict);
        }
        if !self.root_running()? {
            return Err(ProcessError::RootExited);
        }
        let rows =
            crate::listener::windows::established().map_err(|_| ProcessError::ListenerSnapshot)?;
        if !self.root_running()? {
            return Err(ProcessError::RootExited);
        }
        Ok(classify_established(
            rows,
            expected.port(),
            local.port(),
            self.pid,
        ))
    }

    #[cfg(feature = "network")]
    pub(crate) async fn connect_http(
        &self,
        port: u16,
    ) -> Result<tokio::net::TcpStream, ProcessError> {
        if port == 0 || self.listener(port)? != Ownership::ExactRoot {
            return Err(ProcessError::ListenerConflict);
        }
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        tokio::time::timeout(Duration::from_secs(5), async {
            let stream = tokio::net::TcpStream::connect(addr)
                .await
                .map_err(|_| ProcessError::SocketConnect)?;
            let local = stream
                .local_addr()
                .map_err(|_| ProcessError::SocketConnect)?;
            loop {
                match self.socket_owner(local, stream.peer_addr(), addr)? {
                    Ownership::ExactRoot => return Ok(stream),
                    Ownership::Conflict => return Err(ProcessError::ListenerConflict),
                    Ownership::Absent => tokio::time::sleep(Duration::from_millis(20)).await,
                }
            }
        })
        .await
        .map_err(|_| ProcessError::SocketOwnershipTimeout)?
    }

    pub fn request_termination(&mut self) -> Result<(), ProcessError> {
        if self.active_processes()? != 0 && unsafe { TerminateJobObject(handle(&self.job), 1) } == 0
        {
            return Err(ProcessError::Terminate(last_error()));
        }
        Ok(())
    }

    pub fn cleanup_confirmed(&self) -> Result<bool, ProcessError> {
        Ok(self.active_processes()? == 0 && !self.root_running()?)
    }

    /// Explicit stop checks accounting, not just root exit. Retain this
    /// ownership object on timeout and refuse another Connect until confirmed.
    pub fn terminate_and_confirm(&mut self, budget: Duration) -> Result<(), ProcessError> {
        self.request_termination()?;
        let deadline = Instant::now() + budget.min(Duration::from_secs(10));
        loop {
            if self.cleanup_confirmed()? {
                return Ok(());
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(ProcessError::CleanupTimeout);
            }
            thread::sleep(remaining.min(Duration::from_millis(25)));
        }
    }
}
// Drop closes the unique unnamed job handle (KILL_ON_JOB_CLOSE); explicit
// stop must call terminate_and_confirm instead of relying only on Drop.

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "optional idle measurement, requires locked Supergateway files and RMB_FIXTURE_NODE"]
    fn supergateway_idle() {
        use windows_sys::Win32::Foundation::FILETIME;
        use windows_sys::Win32::System::ProcessStatus::{
            GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
        };
        use windows_sys::Win32::System::Threading::GetProcessTimes;
        let node = std::path::PathBuf::from(std::env::var_os("RMB_FIXTURE_NODE").unwrap());
        let digest = crate::provenance::parse_digest(
            "d702daa815eabbff763c7d3808e235cf031cf2ca70211b56847bc72f51e240e5",
        )
        .unwrap();
        let exe = VerifiedExecutable::verify(&node, digest).unwrap();
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../legacy-electron")
            .canonicalize()
            .unwrap();
        let cwd = std::path::PathBuf::from(dir.to_str().unwrap().strip_prefix(r"\\?\").unwrap());
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let args = [
            "--permission",
            "--allow-fs-read=.",
            "node_modules/supergateway/dist/index.js",
            "--stdio",
            "node tests/mock-mcp.cjs",
            "--outputTransport",
            "streamableHttp",
            "--host",
            "127.0.0.1",
            "--port",
            &port.to_string(),
        ]
        .map(OsString::from);
        let env = [
            ("SystemRoot".into(), std::env::var_os("SystemRoot").unwrap()),
            ("SUPERGATEWAY_API_KEY".into(), "a".repeat(64).into()),
        ];
        let start = Instant::now();
        let mut job = OwnedJob::spawn(exe, &args, &cwd, &env).unwrap();
        while job.listener(port).unwrap() == Ownership::Absent {
            assert!(start.elapsed() < Duration::from_secs(10));
            thread::sleep(Duration::from_millis(25));
        }
        assert_eq!(job.listener(port), Ok(Ownership::ExactRoot));
        println!("job_processes={}", job.active_processes().unwrap());
        println!("idle listener ready_ms={}", start.elapsed().as_millis());
        let sample = || {
            let mut memory = PROCESS_MEMORY_COUNTERS::default();
            let mut created = FILETIME::default();
            let mut ended = FILETIME::default();
            let mut kernel = FILETIME::default();
            let mut user = FILETIME::default();
            let root = handle(&job.root);
            // SAFETY: the process handle is owned and all output structs are initialized.
            unsafe {
                assert_ne!(
                    GetProcessMemoryInfo(
                        root,
                        &mut memory,
                        size_of::<PROCESS_MEMORY_COUNTERS>() as u32
                    ),
                    0
                );
                assert_ne!(
                    GetProcessTimes(root, &mut created, &mut ended, &mut kernel, &mut user),
                    0
                );
            }
            let ticks = |value: FILETIME| {
                u64::from(value.dwHighDateTime) << 32 | u64::from(value.dwLowDateTime)
            };
            (memory.WorkingSetSize, ticks(kernel) + ticks(user))
        };
        thread::sleep(Duration::from_secs(2));
        let before = sample();
        thread::sleep(Duration::from_secs(10));
        let after = sample();
        println!(
            "working_set_bytes={} cpu_100ns_delta={}",
            after.0,
            after.1 - before.1
        );
        job.terminate_and_confirm(Duration::from_secs(5)).unwrap();
    }

    #[test]
    fn quote_windows_unicode_spaces_and_trailing_slash() {
        let input = OsString::from("C:\\my dir\\");
        let mut out = Vec::new();
        quote(&input, &mut out).unwrap();
        assert_eq!(String::from_utf16(&out).unwrap(), "\"C:\\my dir\\\\\"");
        let mut quoted = Vec::new();
        quote(OsStr::new("a\"b"), &mut quoted).unwrap();
        assert_eq!(String::from_utf16(&quoted).unwrap(), "\"a\\\"b\"");
    }
    #[test]
    fn explicit_environment_rejects_duplicate() {
        let entries = [("PATH".into(), "A".into()), ("Path".into(), "B".into())];
        assert!(matches!(
            environment(&entries),
            Err(ProcessError::InvalidEnvironment)
        ));
        assert_eq!(&*environment(&[]).unwrap(), &[0u16, 0]);
    }
}
