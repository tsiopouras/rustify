//! Windows builds made with MinGW (like the cross-compiled release) can't link Microsoft's
//! static WebView2 loader, and linking `WebView2Loader.dll` normally would stop Rustify from
//! starting at all wherever that file is missing. Instead the loader (a Microsoft
//! redistributable) travels inside the .exe and is unpacked and loaded the first time the
//! in-app player starts. If that fails, only the in-app player is affected.

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::sync::OnceLock;

static DLL: &[u8] = include_bytes!("../assets/WebView2Loader.dll");

type Create = unsafe extern "system" fn(*const u16, *const u16, *mut c_void, *mut c_void) -> i32;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
}

const E_FAIL: i32 = 0x8000_4005u32 as i32;

fn loader() -> Option<Create> {
    static FUNC: OnceLock<Option<usize>> = OnceLock::new();
    let addr = (*FUNC.get_or_init(|| {
        // Named by size, so a newer loader never collides with an older unpacked one.
        let path = crate::config::cache_dir().join("player").join(format!("WebView2Loader-{}.dll", DLL.len()));
        if std::fs::read(&path).map(|b| b != DLL).unwrap_or(true) {
            std::fs::create_dir_all(path.parent()?).ok()?;
            let tmp = path.with_extension("part");
            std::fs::write(&tmp, DLL).ok()?;
            std::fs::rename(&tmp, &path).ok()?;
        }
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let module = unsafe { LoadLibraryW(wide.as_ptr()) };
        if module.is_null() {
            return None;
        }
        let f = unsafe { GetProcAddress(module, c"CreateCoreWebView2EnvironmentWithOptions".as_ptr().cast()) };
        (!f.is_null()).then_some(f as usize)
    }))?;
    // SAFETY: the address is the loader's exported function, whose signature this matches.
    Some(unsafe { std::mem::transmute::<usize, Create>(addr) })
}

/// Stands in for the loader DLL's export that `webview2-com-sys` links against.
///
/// # Safety
/// Same contract as the WebView2 loader function of the same name.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn CreateCoreWebView2EnvironmentWithOptions(
    browser_folder: *const u16,
    user_data_folder: *const u16,
    options: *mut c_void,
    handler: *mut c_void,
) -> i32 {
    match loader() {
        Some(f) => unsafe { f(browser_folder, user_data_folder, options, handler) },
        None => E_FAIL,
    }
}
