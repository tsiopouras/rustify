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

/// Runs `f` with a JNI environment and Rustify's activity. A Java exception becomes `None`
/// (and is cleared, so later calls still work).
#[cfg(target_os = "android")]
fn with_activity<T>(f: impl FnOnce(&mut jni::JNIEnv, &jni::objects::JObject) -> jni::errors::Result<T>) -> Option<T> {
    let ctx = ndk_context::android_context();
    // SAFETY: android-activity sets the VM and activity pointers before android_main runs.
    let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) }.ok()?;
    let mut env = vm.attach_current_thread().ok()?;
    let activity = unsafe { jni::objects::JObject::from_raw(ctx.context().cast()) };
    let out = f(&mut env, &activity);
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
    out.ok()
}

/// Android: starts an ACTION_VIEW intent for `url` from Rustify's activity.
#[cfg(target_os = "android")]
fn android_view(url: &str) -> Result<(), &'static str> {
    use jni::objects::JValue;
    with_activity(|env, activity| {
        let jurl = env.new_string(url)?;
        let uri = env.call_static_method("android/net/Uri", "parse", "(Ljava/lang/String;)Landroid/net/Uri;", &[JValue::Object(&jurl)])?.l()?;
        let action = env.new_string("android.intent.action.VIEW")?;
        let intent = env.new_object("android/content/Intent", "(Ljava/lang/String;Landroid/net/Uri;)V", &[JValue::Object(&action), JValue::Object(&uri)])?;
        // Started from outside an activity task stack when needed.
        env.call_method(&intent, "addFlags", "(I)Landroid/content/Intent;", &[JValue::Int(0x1000_0000)])?;
        env.call_method(activity, "startActivity", "(Landroid/content/Intent;)V", &[JValue::Object(&intent)])?;
        Ok(())
    })
    .ok_or("no app can open it")
}

/// The text on the phone's clipboard (egui can't reach Android's clipboard itself).
pub fn clipboard_get() -> Option<String> {
    #[cfg(target_os = "android")]
    {
        use jni::objects::{JString, JValue};
        with_activity(|env, activity| {
            let svc = env.new_string("clipboard")?;
            let cm = env.call_method(activity, "getSystemService", "(Ljava/lang/String;)Ljava/lang/Object;", &[JValue::Object(&svc)])?.l()?;
            let clip = env.call_method(&cm, "getPrimaryClip", "()Landroid/content/ClipData;", &[])?.l()?;
            if clip.is_null() || env.call_method(&clip, "getItemCount", "()I", &[])?.i()? < 1 {
                return Ok(None);
            }
            let item = env.call_method(&clip, "getItemAt", "(I)Landroid/content/ClipData$Item;", &[JValue::Int(0)])?.l()?;
            let text = env.call_method(&item, "coerceToText", "(Landroid/content/Context;)Ljava/lang/CharSequence;", &[JValue::Object(activity)])?.l()?;
            if text.is_null() {
                return Ok(None);
            }
            let s = env.call_method(&text, "toString", "()Ljava/lang/String;", &[])?.l()?;
            Ok(Some(env.get_string(&JString::from(s))?.into()))
        })
        .flatten()
    }
    #[cfg(not(target_os = "android"))]
    {
        None
    }
}

/// Puts `text` on the phone's clipboard.
pub fn clipboard_set(text: &str) {
    #[cfg(target_os = "android")]
    {
        use jni::objects::JValue;
        with_activity(|env, activity| {
            let svc = env.new_string("clipboard")?;
            let cm = env.call_method(activity, "getSystemService", "(Ljava/lang/String;)Ljava/lang/Object;", &[JValue::Object(&svc)])?.l()?;
            let (label, value) = (env.new_string("Rustify")?, env.new_string(text)?);
            let clip = env
                .call_static_method("android/content/ClipData", "newPlainText", "(Ljava/lang/CharSequence;Ljava/lang/CharSequence;)Landroid/content/ClipData;", &[JValue::Object(&label), JValue::Object(&value)])?
                .l()?;
            env.call_method(&cm, "setPrimaryClip", "(Landroid/content/ClipData;)V", &[JValue::Object(&clip)])?;
            Ok(())
        });
    }
    #[cfg(not(target_os = "android"))]
    let _ = text;
}

/// Space the phone itself covers, in pixels: (top, bottom). The top is the status bar; the
/// bottom is the navigation bar or, while it's up, the keyboard (Android 11+ reports that).
pub fn safe_insets_px() -> (f32, f32) {
    #[cfg(target_os = "android")]
    {
        use jni::objects::JValue;
        let Some(app) = ANDROID.get() else { return (0.0, 0.0) };
        // Where Android wants content placed: below the status bar, above the navigation bar.
        let rect = app.content_rect();
        let height = app.native_window().map(|w| w.height()).unwrap_or(0);
        let top = rect.top.max(0) as f32;
        let bars_bottom = if height > 0 && rect.bottom > 0 { (height - rect.bottom).max(0) as f32 } else { 0.0 };
        // The keyboard, from the window insets.
        let ime = with_activity(|env, activity| {
            if env.get_static_field("android/os/Build$VERSION", "SDK_INT", "I")?.i()? < 30 {
                return Ok(0);
            }
            let window = env.call_method(activity, "getWindow", "()Landroid/view/Window;", &[])?.l()?;
            let decor = env.call_method(&window, "getDecorView", "()Landroid/view/View;", &[])?.l()?;
            let insets = env.call_method(&decor, "getRootWindowInsets", "()Landroid/view/WindowInsets;", &[])?.l()?;
            if insets.is_null() {
                return Ok(0);
            }
            let ime = env.call_static_method("android/view/WindowInsets$Type", "ime", "()I", &[])?.i()?;
            let k = env.call_method(&insets, "getInsets", "(I)Landroid/graphics/Insets;", &[JValue::Int(ime)])?.l()?;
            env.get_field(&k, "bottom", "I")?.i()
        })
        .unwrap_or(0);
        (top, bars_bottom.max(ime as f32))
    }
    #[cfg(not(target_os = "android"))]
    {
        (0.0, 0.0)
    }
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
