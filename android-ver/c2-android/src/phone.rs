//! The launcher activity's way to the game activity. Both are activities of
//! this one app, each in a process of its own (`AndroidManifest.xml`), so the
//! launcher cannot call the game: it writes the game's arguments to
//! `files/launch-args.txt` and starts the game activity, whose process reads
//! the file (`crate::take_launch_args`).

#[cfg(target_os = "android")]
use std::path::Path;

#[cfg(target_os = "android")]
use jni::objects::{JObject, JValue};
#[cfg(target_os = "android")]
use jni::JavaVM;

#[cfg(target_os = "android")]
use crate::LAUNCH_ARGS_FILE;

#[cfg(target_os = "android")]
/// The class of the game activity: the platform's own `NativeActivity`.
const GAME_ACTIVITY: &str = "android.app.NativeActivity";

#[cfg(target_os = "android")]
/// Whether this process is the launcher's (`android:process=":launcher"`).
pub(crate) fn is_launcher_process() -> bool {
    std::fs::read("/proc/self/cmdline")
        .is_ok_and(|b| process_is_launcher(b.split(|c| *c == 0).next().unwrap_or_default()))
}

/// The process name from `/proc/self/cmdline`: the launcher's ends in
/// `:launcher`.
pub fn process_is_launcher(name: &[u8]) -> bool {
    name.ends_with(b":launcher")
}

#[cfg(target_os = "android")]
/// Starts the game activity. `Some(args)`: for a hunt with them (written for
/// the game to read); `None`: for the installed game as it is.
pub fn start_game(
    app: &winit::platform::android::activity::AndroidApp,
    files: &Path,
    args: Option<Vec<String>>,
) -> Result<(), String> {
    let file = files.join(LAUNCH_ARGS_FILE);
    match args {
        Some(args) => std::fs::write(&file, args.join("\n")).map_err(|e| e.to_string())?,
        // A hunt that never started must not decide this one.
        None => {
            let _ = std::fs::remove_file(&file);
        }
    }
    start_activity(app).inspect_err(|_| {
        let _ = std::fs::remove_file(&file);
    })
}

#[cfg(target_os = "android")]
#[allow(unsafe_code)] // the JNI handles android-activity hands out
fn start_activity(app: &winit::platform::android::activity::AndroidApp) -> Result<(), String> {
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
    let package = env
        .call_method(&activity, "getPackageName", "()Ljava/lang/String;", &[])
        .and_then(|v| v.l())
        .map_err(e)?;
    let class = env.new_string(GAME_ACTIVITY).map_err(e)?;
    let intent = env
        .new_object("android/content/Intent", "()V", &[])
        .map_err(e)?;
    env.call_method(
        &intent,
        "setClassName",
        "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
        &[JValue::Object(&package), JValue::Object(&class)],
    )
    .map_err(e)?;
    env.call_method(
        &activity,
        "startActivity",
        "(Landroid/content/Intent;)V",
        &[JValue::Object(&intent)],
    )
    .map_err(e)?;
    if env.exception_check().map_err(e)? {
        let _ = env.exception_clear();
        return Err("Android would not start the game activity.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_launcher_process_is_the_one_named_for_it() {
        assert!(process_is_launcher(b"io.github.c2rs:launcher"));
        assert!(process_is_launcher(b"io.github.c2rs.mine:launcher"));
        assert!(!process_is_launcher(b"io.github.c2rs"));
        assert!(!process_is_launcher(b""));
    }
}
