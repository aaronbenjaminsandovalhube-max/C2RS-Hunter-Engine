//! The phone's system file picker (Storage Access Framework), opened from the
//! launcher's activity. `SafPicker.java` opens it and copies the file picked
//! into the given folder; the copy comes back through `pick::picked`.

use std::path::Path;

use jni::objects::{JClass, JObject, JValue};
use jni::JavaVM;

/// The Java class that opens the picker (`android-ver/java`).
const SAF_CLASS: &str = "io.github.c2rs.SafPicker";

/// Opens the system picker for one file that must end in one of `exts` (none:
/// any). The file picked is copied into `folder`.
#[allow(unsafe_code)] // the JNI handles android-activity hands out
pub fn open(folder: &Path, exts: &[&str]) -> Result<(), String> {
    let app = crate::phone::app().ok_or("The app is not ready yet.")?;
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
    let dir = folder.display().to_string();
    let exts = exts.join(",");
    // A local frame frees the references made here at its end.
    let r = env.with_local_frame(32, |env| -> jni::errors::Result<()> {
        // The app's own class loader: a thread started by the system does not
        // see the app's classes through the default one.
        let loader = env
            .call_method(
                &activity,
                "getClassLoader",
                "()Ljava/lang/ClassLoader;",
                &[],
            )?
            .l()?;
        let name = env.new_string(SAF_CLASS)?;
        let class = JClass::from(
            env.call_method(
                &loader,
                "loadClass",
                "(Ljava/lang/String;)Ljava/lang/Class;",
                &[JValue::Object(&name)],
            )?
            .l()?,
        );
        let dir = env.new_string(dir.as_str())?;
        let exts = env.new_string(exts.as_str())?;
        env.call_static_method(
            &class,
            "start",
            "(Landroid/app/Activity;Ljava/lang/String;Ljava/lang/String;)V",
            &[
                JValue::Object(&activity),
                JValue::Object(&dir),
                JValue::Object(&exts),
            ],
        )?;
        Ok(())
    });
    crate::phone::jni_result(&mut env, r, "Android would not open its file picker.")
}
