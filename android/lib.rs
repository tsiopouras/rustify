//! Rustify for Android: the NativeActivity entry point. The app itself is the `rustify` library.

#[unsafe(no_mangle)]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    if let Err(e) = rustify::run_android(app) {
        eprintln!("Rustify stopped: {e}");
    }
}
