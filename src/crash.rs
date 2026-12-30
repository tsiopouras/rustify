//! Bringing Rustify back after a crash. The program first runs as a tiny watcher that starts the
//! real one and waits. If that ends in a crash (also one no Rust code can catch, like a graphics
//! driver fault) the watcher starts it again, and it carries on where it was.

use std::process::{Command, ExitStatus};
use std::time::{Duration, Instant};

const WATCHED: &str = "RUSTIFY_WATCHED";
/// Started again by the watcher after a crash.
pub const RECOVERED: &str = "--recovered";
/// It crashed twice in a row right after starting: don't resume the song this time.
pub const SAFE: &str = "--safe";

/// Did the program crash, rather than being closed, ended by the user or stopped at sign-out?
#[cfg(windows)]
fn crashed(status: &ExitStatus) -> Option<String> {
    crash_code(status.code()? as u32)
}

#[cfg(unix)]
fn crashed(status: &ExitStatus) -> Option<String> {
    use std::os::unix::process::ExitStatusExt;
    match status.signal() {
        Some(n @ (4 | 6 | 7 | 8 | 10 | 11)) => Some(format!("signal {n}")),
        Some(_) => None,
        None => crash_code(status.code()? as u32),
    }
}

fn crash_code(code: u32) -> Option<String> {
    match code {
        // Ctrl+C, and Windows shutting down or signing out.
        0xC000_013A | 0xC000_0142 | 0xC000_026B => None,
        101 => Some("an internal error".into()),
        0xC000_0005 => Some("memory access error 0xC0000005".into()),
        0xC000_00FD => Some("stack overflow 0xC00000FD".into()),
        c if c >= 0xC000_0000 => Some(format!("error 0x{c:08X}")),
        _ => None,
    }
}

/// Run the app under the watcher. Returns only in the process that should be the app itself.
pub fn watch() {
    // The app inside a macOS bundle has to be the process the system started.
    if cfg!(target_os = "macos") {
        return;
    }
    if std::env::var_os(WATCHED).is_some() {
        // SAFETY: the first thing `main` does, before any other thread exists. Programs started
        // later (also a new copy after an update) must not inherit it.
        unsafe { std::env::remove_var(WATCHED) };
        return;
    }
    let args: Vec<_> = std::env::args_os().skip(1).filter(|a| a != RECOVERED && a != SAFE).collect();
    let (mut again, mut quick) = (false, 0);
    loop {
        let Some(exe) = crate::update::program() else { return };
        let mut cmd = Command::new(exe);
        cmd.env(WATCHED, "1");
        if !again {
            cmd.args(&args);
        } else {
            // Whether it was minimized is remembered in the settings.
            cmd.args(args.iter().filter(|a| *a != "--minimized")).arg(RECOVERED);
            if quick >= 2 {
                cmd.arg(SAFE);
            }
        }
        let started = Instant::now();
        let Ok(status) = cmd.spawn().and_then(|mut c| c.wait()) else {
            if again {
                std::process::exit(1);
            }
            return; // Can't watch here: run without.
        };
        let Some(why) = crashed(&status) else { std::process::exit(status.code().unwrap_or(0)) };
        crate::report::note_crash(&why);
        quick = if started.elapsed() < Duration::from_secs(60) { quick + 1 } else { 0 };
        if quick > 3 {
            std::process::exit(1); // It can't start at all; don't loop. The next start shows the report.
        }
        again = true;
        std::thread::sleep(Duration::from_millis(400));
    }
}

/// Windows: write down where a crash outside Rust happened (which driver or library), and don't
/// let the "stopped working" window hold up the restart.
#[cfg(windows)]
pub fn catch_faults() {
    use windows::Win32::Foundation::HMODULE;
    use windows::Win32::System::Diagnostics::Debug::{SetErrorMode, SetUnhandledExceptionFilter, EXCEPTION_POINTERS, SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX};
    use windows::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT};

    unsafe extern "system" fn fault(info: *const EXCEPTION_POINTERS) -> i32 {
        // SAFETY: Windows passes valid pointers for the length of this call.
        unsafe {
            if let Some(rec) = info.as_ref().and_then(|i| i.ExceptionRecord.as_ref()) {
                let at = rec.ExceptionAddress as usize;
                let mut module = HMODULE::default();
                let mut name = [0u16; 260];
                let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
                let place = if GetModuleHandleExW(flags, windows::core::PCWSTR(at as *const u16), &mut module).is_ok() {
                    let n = GetModuleFileNameW(Some(module), &mut name) as usize;
                    let file = String::from_utf16_lossy(&name[..n.min(name.len())]);
                    format!("{}+0x{:x}", file.rsplit('\\').next().unwrap_or("?"), at - module.0 as usize)
                } else {
                    format!("0x{at:x}")
                };
                crate::report::note_crash(&format!("error 0x{:08X} in {place}", rec.ExceptionCode.0 as u32));
            }
        }
        1 // EXCEPTION_EXECUTE_HANDLER: end the program with the error's own code.
    }
    // SAFETY: plain process-wide settings; `fault` lives as long as the program.
    unsafe {
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
        SetUnhandledExceptionFilter(Some(fault));
    }
}

#[cfg(test)]
mod tests {
    use super::crash_code;

    #[test]
    fn only_crashes_bring_it_back() {
        for closed in [0, 1, 0xC000_013A, 0xC000_0142, 0x4001_0004] {
            assert_eq!(crash_code(closed), None, "{closed:x}"); // 1 = ended in Task Manager
        }
        for crash in [101, 0xC000_0005, 0xC000_0409, 0xC000_0374] {
            assert!(crash_code(crash).is_some(), "{crash:x}");
        }
    }
}
