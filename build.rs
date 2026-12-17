fn main() {
    // Embed the application icon and version info into the Windows executable.
    #[cfg(windows)]
    {}
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico")
            .set("ProductName", "Rustify")
            .set("FileDescription", "Rustify — Music, refined.")
            .set("CompanyName", "Trampis, gvnx & Claude")
            .set("LegalCopyright", "Created by Trampis, gvnx and Claude");
        if let Err(e) = res.compile() {
            println!("cargo:warning=could not embed Windows resources: {e}");
        }
    }
    println!("cargo:rerun-if-changed=assets/icon.ico");
}
