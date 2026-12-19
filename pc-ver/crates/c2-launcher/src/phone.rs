//! The Android app's side of starting a game. The launcher and the game are
//! two activities of one app, each in a process of its own (a winit event
//! loop runs once per process), so the launcher cannot call the game: it asks
//! the host, `c2-android`, which writes the game's arguments where the game
//! process reads them and starts its activity.

use std::path::PathBuf;
use std::sync::OnceLock;

/// The call that starts the game activity (see [`PhoneHost::start_game`]).
pub type StartGame = Box<dyn Fn(Option<Vec<String>>) -> Result<(), String> + Send + Sync>;

/// What the app around the launcher provides.
pub struct PhoneHost {
    /// The app's files folder: the installed game (`game/`), add-ons and
    /// the saves' parent folder.
    pub files: PathBuf,
    /// The script mods' folder, `files/scripts`: the one the game reads.
    pub scripts: PathBuf,
    /// Starts the game activity. `Some(args)`: a hunt with these `c2-pc`
    /// arguments (`play <game> --overlay .. --mod ..`). `None`: the installed
    /// game as it is, or the screen that gets one from the PC when none is.
    pub start_game: StartGame,
}

static HOST: OnceLock<PhoneHost> = OnceLock::new();

/// Registers the host; the first call wins.
#[cfg(any(target_os = "android", test))]
pub(crate) fn set_host(host: PhoneHost) {
    let _ = HOST.set(host);
}

/// The host, on the phone.
pub(crate) fn host() -> Option<&'static PhoneHost> {
    HOST.get()
}

/// Whether a game is installed in the app's files folder (`game/`).
pub(crate) fn installed_game() -> bool {
    host().is_some_and(|h| h.files.join("game").is_dir())
}

/// The system bars' room (status bar, navigation bar, cutout) around the
/// launcher's window, in physical pixels: top, bottom, left, right.
pub(crate) type Insets = [i32; 4];

/// The top padding (points) used when the system reports no inset: a status
/// bar's usual height.
pub(crate) const FALLBACK_TOP: f32 = 28.0;

/// The padding in points (top, bottom, left, right) for `insets` pixels at
/// `pixels_per_point`. No top inset (unreported, or the platform reported
/// none) gets [`FALLBACK_TOP`], as the status bar covers the title then too.
pub(crate) fn padding(insets: Option<Insets>, pixels_per_point: f32) -> [f32; 4] {
    let ppp = if pixels_per_point > 0.0 {
        pixels_per_point
    } else {
        1.0
    };
    let [top, bottom, left, right] = insets.unwrap_or([0; 4]).map(|p| p.max(0) as f32 / ppp);
    [
        if top > 0.0 { top } else { FALLBACK_TOP },
        bottom,
        left,
        right,
    ]
}

#[cfg(target_os = "android")]
static APP: OnceLock<android_activity::AndroidApp> = OnceLock::new();

/// Keeps the activity, to read its insets.
#[cfg(target_os = "android")]
pub(crate) fn set_app(app: android_activity::AndroidApp) {
    let _ = APP.set(app);
}

/// The launcher's activity, for the calls that need it (the file picker, links).
#[cfg(target_os = "android")]
pub(crate) fn app() -> Option<&'static android_activity::AndroidApp> {
    APP.get()
}

/// The system bars' insets now: the window less its content rect.
#[cfg(target_os = "android")]
pub(crate) fn system_insets() -> Option<Insets> {
    let app = APP.get()?;
    let r = app.content_rect();
    let w = app.native_window()?;
    Some([r.top, w.height() - r.bottom, r.left, w.width() - r.right])
}

#[cfg(not(target_os = "android"))]
pub(crate) fn system_insets() -> Option<Insets> {
    None
}

/// Ends a JNI call made by the launcher: a Java exception still pending is
/// cleared (the next JNI call on this thread would otherwise misbehave), and
/// its text, or `fallback`, is the error.
#[cfg(target_os = "android")]
pub(crate) fn jni_result<T>(
    env: &mut jni::JNIEnv,
    r: jni::errors::Result<T>,
    fallback: &str,
) -> Result<T, String> {
    let pending = env.exception_check().unwrap_or(true);
    match r {
        Ok(v) if !pending => Ok(v),
        Err(e) => {
            let _ = env.exception_clear();
            Err(e.to_string())
        }
        Ok(_) => {
            let _ = env.exception_clear();
            Err(fallback.into())
        }
    }
}

/// Opens `url` in the phone's browser: a VIEW intent started from the
/// launcher's activity.
#[cfg(target_os = "android")]
#[allow(unsafe_code)] // the JNI handles android-activity hands out
pub(crate) fn open_url(url: &str) -> Result<(), String> {
    let app = APP.get().ok_or("The app is not ready yet.")?;
    let e = |e: jni::errors::Error| e.to_string();
    // SAFETY: both pointers come from android-activity and live as long as
    // the activity; the VM is only attached to this thread.
    let (vm, activity) = unsafe {
        (
            jni::JavaVM::from_raw(app.vm_as_ptr().cast()).map_err(e)?,
            jni::objects::JObject::from_raw(app.activity_as_ptr().cast()),
        )
    };
    let mut env = vm.attach_current_thread().map_err(e)?;
    let text = url.trim().to_string();
    // A local frame: the references made here are freed at its end, since this
    // thread lives as long as the launcher.
    let r = env.with_local_frame(16, |env| -> jni::errors::Result<()> {
        let text = env.new_string(text.as_str())?;
        let uri = env
            .call_static_method(
                "android/net/Uri",
                "parse",
                "(Ljava/lang/String;)Landroid/net/Uri;",
                &[jni::objects::JValue::Object(&text)],
            )?
            .l()?;
        let action = env.new_string("android.intent.action.VIEW")?;
        let intent = env.new_object(
            "android/content/Intent",
            "(Ljava/lang/String;Landroid/net/Uri;)V",
            &[
                jni::objects::JValue::Object(&action),
                jni::objects::JValue::Object(&uri),
            ],
        )?;
        env.call_method(
            &activity,
            "startActivity",
            "(Landroid/content/Intent;)V",
            &[jni::objects::JValue::Object(&intent)],
        )?;
        Ok(())
    });
    jni_result(&mut env, r, "No app on this phone opens the link.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn insets_become_points_with_a_fallback_for_the_top() {
        assert_eq!(padding(Some([60, 40, 0, 20]), 2.0), [30.0, 20.0, 0.0, 10.0]);
        assert_eq!(padding(None, 2.0), [FALLBACK_TOP, 0.0, 0.0, 0.0]);
        assert_eq!(padding(Some([0, 0, 0, 0]), 2.0)[0], FALLBACK_TOP);
        assert_eq!(
            padding(Some([-5, -5, -5, -5]), 0.0),
            [FALLBACK_TOP, 0.0, 0.0, 0.0]
        );
    }

    static SEEN: Mutex<Vec<Option<Vec<String>>>> = Mutex::new(Vec::new());

    /// The launcher hands the host the instance's arguments, or nothing for
    /// the installed game.
    #[test]
    fn the_host_is_asked_with_the_arguments_or_none() {
        set_host(PhoneHost {
            files: std::env::temp_dir().join("c2-no-such-files-folder"),
            scripts: std::env::temp_dir().join("c2-no-such-files-folder/scripts"),
            start_game: Box::new(|a| {
                SEEN.lock().map_err(|e| e.to_string())?.push(a);
                Ok(())
            }),
        });
        let h = host().expect("host");
        (h.start_game)(Some(vec!["play".into()])).expect("start");
        (h.start_game)(None).expect("start");
        assert_eq!(
            *SEEN.lock().expect("seen"),
            [Some(vec!["play".to_string()]), None]
        );
        assert!(!installed_game());
    }
}
