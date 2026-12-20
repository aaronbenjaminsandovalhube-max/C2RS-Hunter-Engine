//! The Android app's update install, a thin adapter over
//! `UpdateInstaller.java` (`android-ver/java`): it reads what Android says
//! about the downloaded APK and the installed app for [`super::apk_check`],
//! and hands the APK to the system installer, which asks the player to
//! confirm. The APK stays in the app's internal storage; the installer reads
//! it through `UpdateProvider` with a one-off grant.

use std::path::{Path, PathBuf};

use jni::objects::{JClass, JObject, JObjectArray, JString, JValue};
use jni::{JNIEnv, JavaVM};

use super::apk_check::{check_update, PackageInfo};

/// The Java class with the install calls.
const CLASS: &str = "io.github.c2rs.UpdateInstaller";
/// `UpdateInstaller.APK_DIR`: the download's folder in the internal files
/// folder, the one folder `UpdateProvider` serves.
const APK_DIR: &str = "update-apk";

/// Where the release APK is downloaded: the app's internal files folder, out
/// of the shared storage the player and other apps see.
pub fn apk_dir() -> Option<PathBuf> {
    let app = crate::phone::app()?;
    Some(app.internal_data_path()?.join(APK_DIR))
}

/// What a press of Install did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandOff {
    /// The system installer is open on the APK.
    Opened,
    /// The player has not let the app install apps; Android's setting for it
    /// is open instead.
    NeedsPermission,
}

/// Runs `f` with the launcher's activity and `UpdateInstaller`, on this
/// thread; a Java exception becomes `fallback`.
#[allow(unsafe_code)] // the JNI handles android-activity hands out
fn with_installer<T>(
    fallback: &str,
    f: impl FnOnce(&mut JNIEnv, &JObject, &JClass) -> jni::errors::Result<T>,
) -> Result<T, String> {
    let app = crate::phone::app().ok_or("The app is not ready yet.")?;
    let e = |e: jni::errors::Error| e.to_string();
    // SAFETY: both pointers come from android-activity and live as long as
    // the activity; the VM is attached to this thread for the call.
    let (vm, activity) = unsafe {
        (
            JavaVM::from_raw(app.vm_as_ptr().cast()).map_err(e)?,
            JObject::from_raw(app.activity_as_ptr().cast()),
        )
    };
    let mut env = vm.attach_current_thread().map_err(e)?;
    // A local frame frees the references made here at its end.
    let r = env.with_local_frame(64, |env| -> jni::errors::Result<T> {
        // The app's own class loader: a thread not started by Java does not
        // see the app's classes through the default one.
        let loader = env
            .call_method(
                &activity,
                "getClassLoader",
                "()Ljava/lang/ClassLoader;",
                &[],
            )?
            .l()?;
        let name = env.new_string(CLASS)?;
        let class = JClass::from(
            env.call_method(
                &loader,
                "loadClass",
                "(Ljava/lang/String;)Ljava/lang/Class;",
                &[JValue::Object(&name)],
            )?
            .l()?,
        );
        f(env, &activity, &class)
    });
    if let Err(jni::errors::Error::JavaException) = r {
        // The exception's own text means nothing to the player.
        let _ = env.exception_clear();
        return Err(fallback.into());
    }
    crate::phone::jni_result(&mut env, r, fallback)
}

/// `UpdateInstaller.info` for the APK at `apk`, or the installed app.
fn info(apk: Option<&Path>) -> Result<Option<PackageInfo>, String> {
    let path = apk.map(|p| p.display().to_string());
    let fields = with_installer("Android could not read the app's details.", |env, a, c| {
        let path = match &path {
            Some(p) => JObject::from(env.new_string(p)?),
            None => JObject::null(),
        };
        let out = env
            .call_static_method(
                c,
                "info",
                "(Landroid/app/Activity;Ljava/lang/String;)[Ljava/lang/String;",
                &[JValue::Object(a), JValue::Object(&path)],
            )?
            .l()?;
        if out.is_null() {
            return Ok(None);
        }
        let out = JObjectArray::from(out);
        let n = env.get_array_length(&out)?;
        let mut fields = Vec::new();
        for i in 0..n {
            let s = JString::from(env.get_object_array_element(&out, i)?);
            fields.push(String::from(env.get_string(&s)?));
        }
        Ok(Some(fields))
    })?;
    Ok(fields.and_then(|f| PackageInfo::from_fields(&f)))
}

/// Refuses the downloaded APK at `apk` unless it is a newer version of this
/// app signed with the same key ([`check_update`]); the error says why.
pub fn check(apk: &Path) -> Result<(), String> {
    let installed = info(None)?.ok_or(
        "Android did not give the installed app's details, so the update was not checked.",
    )?;
    let candidate = info(Some(apk))?.ok_or(
        "Android could not read the downloaded APK as an app, so it was not installed. Try the \
         update again.",
    )?;
    check_update(&installed, &candidate).map_err(|r| r.to_string())
}

/// Hands the downloaded APK at `apk` to the system installer, or opens the
/// setting the player must turn on first.
pub fn hand_off(apk: &Path) -> Result<HandOff, String> {
    let name = apk
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or("the downloaded APK has no name")?;
    if apk_dir().as_deref() != apk.parent() {
        return Err("the downloaded APK is not in the update folder".into());
    }
    with_installer("Android would not open its installer.", |env, a, c| {
        let can = env
            .call_static_method(
                c,
                "canInstall",
                "(Landroid/app/Activity;)Z",
                &[JValue::Object(a)],
            )?
            .z()?;
        if !can {
            env.call_static_method(
                c,
                "openInstallSettings",
                "(Landroid/app/Activity;)V",
                &[JValue::Object(a)],
            )?;
            return Ok(HandOff::NeedsPermission);
        }
        let name = env.new_string(&name)?;
        env.call_static_method(
            c,
            "install",
            "(Landroid/app/Activity;Ljava/lang/String;)V",
            &[JValue::Object(a), JValue::Object(&name)],
        )?;
        Ok(HandOff::Opened)
    })
}
