fn main() {
    // Embed the application icon and version info into the Windows executable.
    #[cfg(windows)]
    {}
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico")
            .set("ProductName", "Rustify")
            .set("FileDescription", "Rustify — Music, refined.")
            .set("CompanyName", "Trampis, Gvnx & Claude")
            .set("LegalCopyright", "Created by Trampis, Gvnx and Claude");
        if let Err(e) = res.compile() {
            println!("cargo:warning=could not embed Windows resources: {e}");
        }
    }
    // MinGW: `webview2-com-sys` links "WebView2Loader.dll". Give the linker an empty library of
    // that name; Rustify supplies the one function itself (src/webview2_loader.rs), so the .exe
    // doesn't need the DLL beside it to start.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
        let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
        for name in ["libWebView2Loader.dll.a", "WebView2Loader.dll.lib"] {
            std::fs::write(out.join(name), b"!<arch>\n").unwrap();
        }
        println!("cargo:rustc-link-search=native={}", out.display());
    }
    println!("cargo:rerun-if-changed=assets/icon.ico");
}
