//! Shares a text with another app: Android's share sheet (`ACTION_SEND`,
//! `text/plain`). Used for a benchmark's summary, which has no machine names.

use jni::objects::{JObject, JValue};
use jni::JavaVM;

/// Opens the share sheet with `text`.
#[allow(unsafe_code)] // the JNI handles android-activity hands out
pub fn share_text(
    app: &winit::platform::android::activity::AndroidApp,
    text: &str,
) -> Result<(), String> {
    let e = |e: jni::errors::Error| e.to_string();
    // SAFETY: both pointers come from android-activity and live as long as
    // the activity; the VM is only attached to this thread.
    let (vm, activity) = unsafe {
        (
            JavaVM::from_raw(app.vm_as_ptr().cast()).map_err(e)?,
            JObject::from_raw(app.activity_as_ptr().cast()),
        )
    };
    let mut env = vm.attach_current_thread().map_err(e)?;
    let action = env.new_string("android.intent.action.SEND").map_err(e)?;
    let intent = env
        .new_object(
            "android/content/Intent",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&action)],
        )
        .map_err(e)?;
    let mime = env.new_string("text/plain").map_err(e)?;
    env.call_method(
        &intent,
        "setType",
        "(Ljava/lang/String;)Landroid/content/Intent;",
        &[JValue::Object(&mime)],
    )
    .map_err(e)?;
    let key = env.new_string("android.intent.extra.TEXT").map_err(e)?;
    let body = env.new_string(text).map_err(e)?;
    env.call_method(
        &intent,
        "putExtra",
        "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
        &[JValue::Object(&key), JValue::Object(&body)],
    )
    .map_err(e)?;
    let title = env.new_string("Share benchmark result").map_err(e)?;
    let chooser = env
        .call_static_method(
            "android/content/Intent",
            "createChooser",
            "(Landroid/content/Intent;Ljava/lang/CharSequence;)Landroid/content/Intent;",
            &[JValue::Object(&intent), JValue::Object(&title)],
        )
        .and_then(|v| v.l())
        .map_err(e)?;
    env.call_method(
        &activity,
        "startActivity",
        "(Landroid/content/Intent;)V",
        &[JValue::Object(&chooser)],
    )
    .map_err(e)?;
    if env.exception_check().map_err(e)? {
        let _ = env.exception_clear();
        return Err("Android would not open the share sheet.".into());
    }
    Ok(())
}
