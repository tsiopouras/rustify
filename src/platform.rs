//! The few things Android does differently: opening links, the keyboard, the Spotify app.

#[cfg(target_os = "android")]
pub use winit::platform::android::activity::AndroidApp;

#[cfg(target_os = "android")]
static ANDROID: std::sync::OnceLock<AndroidApp> = std::sync::OnceLock::new();

#[cfg(target_os = "android")]
pub fn set_android_app(app: AndroidApp) {
    let _ = ANDROID.set(app);
}

/// Opens a web page (or an app link such as `spotify:`) with the system.
pub fn open_url(url: &str) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        android_view(url).map_err(|e| format!("Couldn't open the link: {e}"))
    }
    #[cfg(not(target_os = "android"))]
    {
        open::that_detached(url).map_err(|e| e.to_string())
    }
}

/// Android: starts an ACTION_VIEW intent for `url` from Rustify's activity.
#[cfg(target_os = "android")]
fn android_view(url: &str) -> jni::errors::Result<()> {
    use jni::objects::{JObject, JValue};
    let ctx = ndk_context::android_context();
    // SAFETY: android-activity sets the VM and activity pointers before android_main runs.
    let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) }?;
    let mut env = vm.attach_current_thread()?;
    let activity = unsafe { JObject::from_raw(ctx.context().cast()) };
    let jurl = env.new_string(url)?;
    let uri = env.call_static_method("android/net/Uri", "parse", "(Ljava/lang/String;)Landroid/net/Uri;", &[JValue::Object(&jurl)])?.l()?;
    let action = env.new_string("android.intent.action.VIEW")?;
    let intent = env.new_object("android/content/Intent", "(Ljava/lang/String;Landroid/net/Uri;)V", &[JValue::Object(&action), JValue::Object(&uri)])?;
    // Started from outside an activity task stack when needed.
    env.call_method(&intent, "addFlags", "(I)Landroid/content/Intent;", &[JValue::Int(0x1000_0000)])?;
    env.call_method(&activity, "startActivity", "(Landroid/content/Intent;)V", &[JValue::Object(&intent)])?;
    Ok(())
}

/// Shows or hides the phone's keyboard (egui asks for it when a text field is focused).
pub fn soft_keyboard(show: bool) {
    #[cfg(target_os = "android")]
    if let Some(app) = ANDROID.get() {
        if show { app.show_soft_input(true) } else { app.hide_soft_input(true) }
    }
    #[cfg(not(target_os = "android"))]
    let _ = show;
}
