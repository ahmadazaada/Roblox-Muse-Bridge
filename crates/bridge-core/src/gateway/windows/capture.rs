use super::*;
use std::{os::windows::ffi::OsStringExt, thread};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HWND, LPARAM},
    System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    },
    UI::WindowsAndMessaging::*,
};

pub(in crate::gateway) struct Policy {
    pub studio: PathBuf,
    pub cancel: watch::Receiver<bool>,
}

struct Search<'a> {
    studio: &'a std::path::Path,
    windows: Vec<Window>,
}

#[derive(Clone, Copy)]
struct Window {
    hwnd: isize,
    pid: u32,
}

impl Window {
    fn current(self) -> bool {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(self.hwnd as HWND, &mut pid) != 0 && pid == self.pid }
    }

    fn minimized(self) -> bool {
        unsafe { IsIconic(self.hwnd as HWND) != 0 }
    }
}

unsafe extern "system" fn find(hwnd: HWND, data: LPARAM) -> i32 {
    // EnumWindows calls synchronously while Search remains on the stack.
    let search = unsafe { &mut *(data as *mut Search<'_>) };
    unsafe {
        if IsWindowVisible(hwnd) == 0
            || !GetWindow(hwnd, GW_OWNER).is_null()
            || GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_MINIMIZEBOX == 0
        {
            return 1;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return 1;
        }
        let mut path = [0u16; 1024];
        let mut size = path.len() as u32;
        let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut size);
        CloseHandle(process);
        if ok != 0
            && OsString::from_wide(&path[..size as usize])
                .eq_ignore_ascii_case(search.studio.as_os_str())
        {
            search.windows.push(Window {
                hwnd: hwnd as isize,
                pid,
            });
        }
    }
    1
}

struct Restored(Window);

pub(in crate::gateway) struct CaptureLease {
    done: std::sync::mpsc::Sender<()>,
    watchdog: Option<thread::JoinHandle<()>>,
}

impl Drop for CaptureLease {
    fn drop(&mut self) {
        let _ = self.done.send(());
        if let Some(watchdog) = self.watchdog.take() {
            let _ = watchdog.join();
        }
    }
}

impl Drop for Restored {
    fn drop(&mut self) {
        let window = self.0;
        if window.current() && !window.minimized() {
            unsafe {
                ShowWindowAsync(window.hwnd as HWND, SW_SHOWMINNOACTIVE);
            }
        }
    }
}

impl Policy {
    pub(in crate::gateway) fn prepare(&self, reply: &Reply) -> Result<Option<CaptureLease>, Code> {
        let mut search = Search {
            studio: &self.studio,
            windows: Vec::new(),
        };
        if unsafe { EnumWindows(Some(find), &mut search as *mut _ as LPARAM) } == 0 {
            return Err(Code::ToolError);
        }
        let [window] = search.windows.as_slice() else {
            return Err(Code::ToolError);
        };
        let window = *window;
        if !window.current() || *self.cancel.borrow() || reply.is_closed() {
            return Err(Code::Cancelled);
        }
        if !window.minimized() {
            return Ok(None);
        }
        if unsafe { ShowWindowAsync(window.hwnd as HWND, SW_RESTORE) } == 0 {
            return Err(Code::ToolError);
        }
        let guard = Restored(window);
        let start = Instant::now();
        let mut visible = None;
        while start.elapsed() < Duration::from_secs(3) {
            if reply.is_closed() || *self.cancel.borrow() || !window.current() {
                return Err(Code::Cancelled);
            }
            if window.minimized() {
                visible = None;
            } else if visible.get_or_insert_with(Instant::now).elapsed()
                >= Duration::from_millis(850)
            {
                // A blocked stdio read must not leave the user's window open indefinitely.
                let (done, finished) = std::sync::mpsc::channel();
                let watchdog = thread::Builder::new()
                    .spawn(move || {
                        let _ = finished.recv_timeout(Duration::from_secs(30));
                        drop(guard);
                    })
                    .map_err(|_| Code::ToolError)?;
                return Ok(Some(CaptureLease {
                    done,
                    watchdog: Some(watchdog),
                }));
            }
            thread::sleep(Duration::from_millis(25));
        }
        Err(Code::ToolError)
    }
}

#[test]
fn restores_only_minimized_window_and_releases_after_capture() {
    use windows_sys::w;
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("STATIC"),
            w!("Capture fixture"),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            160,
            100,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    assert!(!hwnd.is_null());
    let (_cancel, cancel) = watch::channel(false);
    let policy = Policy {
        studio: std::env::current_exe().unwrap(),
        cancel,
    };
    let (reply, _receiver) = oneshot::channel();
    unsafe {
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
    assert!(policy.prepare(&reply).unwrap().is_none());
    unsafe {
        ShowWindow(hwnd, SW_SHOWMINNOACTIVE);
    }
    assert_ne!(unsafe { IsIconic(hwnd) }, 0);
    let worker = thread::spawn(move || policy.prepare(&reply));
    while !worker.is_finished() {
        let mut message = MSG::default();
        unsafe {
            if PeekMessageW(&mut message, hwnd, 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&message);
            }
        }
        thread::sleep(Duration::from_millis(10));
    }
    let lease = worker.join().unwrap().unwrap().unwrap();
    assert_eq!(unsafe { IsIconic(hwnd) }, 0);
    drop(lease);
    let deadline = Instant::now() + Duration::from_secs(2);
    while unsafe { IsIconic(hwnd) } == 0 && Instant::now() < deadline {
        let mut message = MSG::default();
        unsafe {
            if PeekMessageW(&mut message, hwnd, 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&message);
            }
        }
        thread::sleep(Duration::from_millis(10));
    }
    assert_ne!(unsafe { IsIconic(hwnd) }, 0);
    unsafe {
        DestroyWindow(hwnd);
    }
}
