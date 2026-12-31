//! The renderer receives only a success flag. Clear only the original clipboard
//! contents, while holding the clipboard lock, so different user data survives.
use crate::diagnostics::Code;
use sha2::{Digest, Sha256};
use std::{ptr, time::Duration};
use windows_sys::Win32::{
    Foundation::{GlobalFree, HGLOBAL},
    System::{
        DataExchange::{
            CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber,
            OpenClipboard, SetClipboardData,
        },
        Memory::{GMEM_MOVEABLE, GMEM_ZEROINIT, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock},
    },
};

struct Clipboard;
impl Clipboard {
    fn open(window: isize) -> Result<Self, Code> {
        for attempt in 0..5 {
            if unsafe { OpenClipboard(window as _) } != 0 {
                return Ok(Self);
            }
            if attempt < 4 {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        Err(Code::Clipboard)
    }
}
impl Drop for Clipboard {
    fn drop(&mut self) {
        unsafe { CloseClipboard() };
    }
}

struct Text(HGLOBAL);
impl Drop for Text {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { GlobalFree(self.0) };
        }
    }
}

pub(super) struct Lease([u8; 32], isize, u32);
const CF_UNICODETEXT: u32 = 13;

impl Drop for Lease {
    fn drop(&mut self) {
        clear(self.0, self.1, self.2);
    }
}

fn clear(expected: [u8; 32], window: isize, sequence: u32) {
    let Ok(_guard) = Clipboard::open(window) else {
        return;
    };
    // SAFETY: clipboard stays locked for the read and optional clear. The
    // bounded read uses the size of the OS-owned allocation.
    unsafe {
        if GetClipboardSequenceNumber() != sequence {
            return;
        }
        let handle = GetClipboardData(CF_UNICODETEXT);
        if handle.is_null() {
            return;
        }
        let count = GlobalSize(handle) / std::mem::size_of::<u16>();
        if count == 0 || count > 2048 {
            return;
        }
        let data = GlobalLock(handle).cast::<u16>();
        if data.is_null() {
            return;
        }
        let units = std::slice::from_raw_parts(data, count);
        let matches = units.iter().position(|&c| c == 0).is_some_and(|len| {
            let mut hash = Sha256::new();
            for &unit in &units[..len] {
                hash.update(unit.to_le_bytes());
            }
            let actual: [u8; 32] = hash.finalize().into();
            actual == expected
        });
        GlobalUnlock(handle);
        if matches {
            EmptyClipboard();
        }
    }
}

pub(super) fn copy(window: isize, value: &str) -> Result<Lease, Code> {
    if window == 0 {
        return Err(Code::Clipboard);
    }
    let bytes = value.as_bytes();
    if !value.is_ascii() || value.contains('\0') {
        return Err(Code::Clipboard);
    }
    let mut allocation =
        Text(unsafe { GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, 2 * (bytes.len() + 1)) });
    if allocation.0.is_null() {
        return Err(Code::Clipboard);
    }
    let data = unsafe { GlobalLock(allocation.0) }.cast::<u16>();
    if data.is_null() {
        return Err(Code::Clipboard);
    }
    // SAFETY: the allocation holds one UTF-16 code unit per ASCII byte plus
    // a zero terminator. Windows takes ownership only after SetClipboardData.
    unsafe {
        for (i, byte) in bytes.iter().enumerate() {
            data.add(i).write(u16::from(*byte));
        }
        GlobalUnlock(allocation.0);
    }
    let clipboard = Clipboard::open(window)?;
    if unsafe { EmptyClipboard() } == 0
        || unsafe { SetClipboardData(CF_UNICODETEXT, allocation.0) }.is_null()
    {
        return Err(Code::Clipboard);
    }
    allocation.0 = ptr::null_mut();
    let sequence = unsafe { GetClipboardSequenceNumber() };
    drop(clipboard);
    let mut hash = Sha256::new();
    for &byte in bytes {
        hash.update(u16::from(byte).to_le_bytes());
    }
    let digest: [u8; 32] = hash.finalize().into();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(30)).await;
        clear(digest, window, sequence);
    });
    Ok(Lease(digest, window, sequence))
}
