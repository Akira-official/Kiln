//! Servers that outlived Kiln, because it was killed or crashed. They still hold their world and port.
use crate::{Res, Say};
use std::{fs, path::Path, time::{Duration, Instant}};
use windows_sys::Win32::{Foundation::*, System::{Console::*, Threading::*}};

struct Handle(HANDLE);
impl Drop for Handle { fn drop(&mut self) { unsafe { CloseHandle(self.0); } } }

/// When the process was made. Windows reuses numbers, so the number alone proves nothing.
fn born(h: HANDLE) -> Option<u64> {
    let mut t = [FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 }; 4];
    let [a, b, c, d] = &mut t;
    let ok = unsafe { GetProcessTimes(h, a, b, c, d) };
    (ok != 0).then(|| (t[0].dwHighDateTime as u64) << 32 | t[0].dwLowDateTime as u64)
}

pub fn note(file: &Path, pid: u32, h: HANDLE) {
    let _ = file.parent().map(fs::create_dir_all);
    if let Some(b) = born(h) { let _ = fs::write(file, format!("{pid} {b}")); }
}

fn open(file: &Path) -> Option<(u32, Handle)> {
    let t = fs::read_to_string(file).ok()?;
    let (pid, at) = t.split_once(' ')?;
    let (pid, at) = (pid.parse::<u32>().ok()?, at.parse::<u64>().ok()?);
    let raw = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, 0, pid) };
    if raw.is_null() { return None }
    let h = Handle(raw);
    (born(h.0) == Some(at) && unsafe { WaitForSingleObject(h.0, 0) } == WAIT_TIMEOUT).then_some((pid, h))
}
pub fn alive(file: &Path) -> bool { open(file).is_some() }

/// New programs inherit whether Ctrl+C is ignored, and whoever started Kiln may have switched it off.
pub fn allow_ctrl_c() { unsafe { SetConsoleCtrlHandler(None, 0); } }

/// Press Ctrl+C in the server's own hidden console, which makes it save and close.
pub fn stop(file: &Path) -> Res<()> {
    let Some((pid, h)) = open(file) else { return Ok(()) };
    unsafe {
        FreeConsole();
        if AttachConsole(pid) != 0 {
            SetConsoleCtrlHandler(None, 1); // not for Kiln
            GenerateConsoleCtrlEvent(CTRL_C_EVENT, 0);
            std::thread::sleep(Duration::from_millis(400));
            FreeConsole();
            SetConsoleCtrlHandler(None, 0);
        }
    }
    let end = Instant::now() + Duration::from_secs(60);
    while Instant::now() < end {
        if unsafe { WaitForSingleObject(h.0, 200) } != WAIT_TIMEOUT { let _ = fs::remove_file(file); return Ok(()) }
    }
    Err("The server did not close by itself. You can force it to stop, but it may lose what was not saved.".into())
}

pub fn kill(file: &Path) -> Res<()> {
    let Some((_, h)) = open(file) else { return Ok(()) };
    if unsafe { TerminateProcess(h.0, 1) } == 0 { return Err(std::io::Error::last_os_error()).say("Could not force it to stop") }
    unsafe { WaitForSingleObject(h.0, 5000) };
    let _ = fs::remove_file(file);
    Ok(())
}
