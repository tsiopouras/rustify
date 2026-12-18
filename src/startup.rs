//! "Start with Windows": the per-user Run key (no admin rights, no extra dependency).

#[cfg(windows)]
const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

#[cfg(windows)]
fn reg(args: &[&str]) -> std::io::Result<std::process::ExitStatus> {
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    std::process::Command::new("reg").args(args).creation_flags(NO_WINDOW).status()
}

#[cfg(windows)]
pub fn is_enabled() -> bool {
    reg(&["query", RUN_KEY, "/v", "Rustify"]).map(|s| s.success()).unwrap_or(false)
}

#[cfg(windows)]
pub fn set(enabled: bool) -> Result<(), String> {
    let status = if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let value = format!("\"{}\" --minimized", exe.display());
        reg(&["add", RUN_KEY, "/v", "Rustify", "/t", "REG_SZ", "/d", &value, "/f"])
    } else {
        reg(&["delete", RUN_KEY, "/v", "Rustify", "/f"])
    }
    .map_err(|e| e.to_string())?;
    if status.success() { Ok(()) } else { Err("Windows refused the change.".into()) }
}

#[cfg(not(windows))]
fn desktop_file() -> std::path::PathBuf {
    dirs::config_dir().unwrap_or_default().join("autostart").join("rustify.desktop")
}

#[cfg(not(windows))]
pub fn is_enabled() -> bool {
    desktop_file().exists()
}

#[cfg(not(windows))]
pub fn set(enabled: bool) -> Result<(), String> {
    let path = desktop_file();
    if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        std::fs::create_dir_all(path.parent().unwrap_or(&path)).map_err(|e| e.to_string())?;
        std::fs::write(&path, format!("[Desktop Entry]\nType=Application\nName=Rustify\nExec=\"{}\" --minimized\n", exe.display())).map_err(|e| e.to_string())
    } else {
        match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    }
}
