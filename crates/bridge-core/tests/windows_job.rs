#![cfg(windows)]
// Windows runtime acceptance uses disposable fixtures only.
use bridge_core::{listener::Ownership, process::OwnedJob, provenance::VerifiedExecutable};
use sha2::{Digest, Sha256};
use std::{
    ffi::OsString,
    fs,
    net::{TcpListener, TcpStream},
    os::windows::process::CommandExt,
    process::{Child, Command, Stdio},
    sync::Mutex,
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

static FIXTURE_LOCK: Mutex<()> = Mutex::new(());

const ROLE: &str = "RMB_TEST_ONLY_ROLE";
const ROOT_PORT: &str = "RMB_TEST_ROOT_PORT";
const CHILD_PORT: &str = "RMB_TEST_CHILD_PORT";

fn fixture_env(role: &str, root: u16, child: u16) -> Vec<(OsString, OsString)> {
    let mut env = vec![
        (ROLE.into(), role.into()),
        (ROOT_PORT.into(), root.to_string().into()),
        (CHILD_PORT.into(), child.to_string().into()),
    ];
    for name in ["SystemRoot", "TEMP", "TMP", "SystemDrive"] {
        if let Some(v) = std::env::var_os(name) {
            env.push((name.into(), v));
        }
    }
    env
}
fn fixture_args() -> Vec<OsString> {
    ["--exact", "fixture_entry", "--ignored", "--nocapture"]
        .map(OsString::from)
        .to_vec()
}
fn fixture_proof() -> VerifiedExecutable {
    let path = std::env::current_exe().unwrap();
    let digest = Sha256::digest(fs::read(&path).unwrap()).into();
    // Only this test binary. Self-computed hash is NOT a production trust source.
    VerifiedExecutable::verify(&path, digest).unwrap()
}
fn launch_tree(root: u16, child: u16) -> OwnedJob {
    let cwd = std::env::current_dir().unwrap();
    OwnedJob::spawn(
        fixture_proof(),
        &fixture_args(),
        &cwd,
        &fixture_env("root", root, child),
    )
    .expect("atomic job spawn")
}
fn wait_for(mut check: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if check() {
            return;
        }
        thread::sleep(Duration::from_millis(30));
    }
    panic!("bounded fixture wait expired");
}
fn connected(port: u16) -> bool {
    TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_millis(100)).is_ok()
}
fn ports() -> (u16, u16) {
    let a = TcpListener::bind("127.0.0.1:0").unwrap();
    let b = TcpListener::bind("127.0.0.1:0").unwrap();
    (
        a.local_addr().unwrap().port(),
        b.local_addr().unwrap().port(),
    )
}
struct Controller(Child);
impl Drop for Controller {
    fn drop(&mut self) {
        if self.0.try_wait().ok().flatten().is_none() {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

#[test]
#[ignore = "disposable subprocess entry only; parent tests invoke this"]
fn fixture_entry() {
    let Ok(role) = std::env::var(ROLE) else {
        return;
    };
    let root: u16 = std::env::var(ROOT_PORT).unwrap().parse().unwrap();
    let child: u16 = std::env::var(CHILD_PORT).unwrap().parse().unwrap();
    // Fixture always exits on a bounded deadline, even if launched incorrectly.
    let deadline = Instant::now() + Duration::from_secs(30);
    match role.as_str() {
        "controller" => {
            let _job = launch_tree(root, child);
            while Instant::now() < deadline {
                thread::sleep(Duration::from_millis(50));
            }
        }
        "root" | "grandchild" => {
            let port = if role == "root" { root } else { child };
            let listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
            listener.set_nonblocking(true).unwrap();
            let _descendant = if role == "root" {
                Some(
                    Command::new(std::env::current_exe().unwrap())
                        .args(fixture_args())
                        .env_clear()
                        .envs(fixture_env("grandchild", root, child))
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .creation_flags(CREATE_NO_WINDOW)
                        .spawn()
                        .unwrap(),
                )
            } else {
                None
            };
            let mut sockets = std::collections::VecDeque::new();
            while Instant::now() < deadline {
                if let Ok((socket, _)) = listener.accept() {
                    if sockets.len() >= 16 {
                        sockets.pop_front();
                    }
                    sockets.push_back(socket);
                }
                thread::sleep(Duration::from_millis(10));
            }
        }
        _ => panic!("unknown fixture role"),
    }
}

#[test]
fn stop_confirms_tree_and_refuses_unrelated_or_wildcard_listener() {
    let _serial = FIXTURE_LOCK.lock().unwrap();
    let unrelated = TcpListener::bind("127.0.0.1:0").unwrap();
    let (root, child) = ports();
    let other = unrelated.local_addr().unwrap().port();
    let mut job = launch_tree(root, child);
    wait_for(|| {
        job.listener(root) == Ok(Ownership::ExactRoot)
            && job.active_processes().is_ok_and(|n| n >= 2)
            && connected(child)
    });
    assert_eq!(job.listener(other), Ok(Ownership::Conflict));
    // No HTTP, token or data is sent. The exact connected tuple is validated.
    let socket = job
        .connect_verified(root, Duration::from_secs(2))
        .expect("owned established socket");
    drop(socket);
    assert!(
        job.connect_verified(other, Duration::from_millis(100))
            .is_err()
    );
    assert_eq!(job.listener(child), Ok(Ownership::Conflict)); // actual descendant is not gateway root
    job.terminate_and_confirm(Duration::from_secs(5)).unwrap();
    assert_eq!(job.active_processes(), Ok(0));
    assert_eq!(job.root_running(), Ok(false));
    assert!(job.cleanup_confirmed().unwrap());
    assert!(connected(other));
    wait_for(|| !connected(root) && !connected(child));
}

#[test]
fn crash_of_controller_closes_job_and_both_fixture_listeners() {
    let _serial = FIXTURE_LOCK.lock().unwrap();
    let unrelated = TcpListener::bind("127.0.0.1:0").unwrap();
    let (root, child) = ports();
    let other = unrelated.local_addr().unwrap().port();
    let mut controller = Controller(
        Command::new(std::env::current_exe().unwrap())
            .args(fixture_args())
            .env_clear()
            .envs(fixture_env("controller", root, child))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .unwrap(),
    );
    wait_for(|| connected(root) && connected(child));
    // Kill ONLY the controller Child handle allocated above to simulate crash;
    // never use a PID lookup, process name, or an occupied port to terminate.
    controller.0.kill().unwrap();
    controller.0.wait().unwrap();
    wait_for(|| !connected(root) && !connected(child));
    assert!(connected(other));
}
