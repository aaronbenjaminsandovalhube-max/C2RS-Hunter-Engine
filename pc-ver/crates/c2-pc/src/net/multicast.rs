//! Android `WifiManager.MulticastLock` acquisition and release via JNI.
//!
//! On Android, Wi-Fi chips filter out UDP multicast/broadcast packets unless a
//! `MulticastLock` is held (and `CHANGE_WIFI_MULTICAST_STATE` is declared in the
//! manifest). On non-Android platforms, [`MulticastLock::acquire`] is a no-op.

#[cfg(target_os = "android")]
mod android_jni {
    #![allow(unsafe_code)] // Raw JNI vtable calls against Android's JavaVM / Activity.

    use std::ffi::{c_void, CStr};
    use std::ptr::null_mut;

    use anyhow::{bail, Context, Result};
    use jni_sys::{
        jclass, jmethodID, jobject, jvalue, JNIEnv, JavaVM, JNI_EDETACHED, JNI_OK, JNI_VERSION_1_6,
    };

    /// RAII guard holding an acquired Android `WifiManager.MulticastLock`.
    pub struct MulticastLock {
        vm: *mut JavaVM,
        lock: jobject,
    }

    impl MulticastLock {
        /// Acquires `WifiManager.MulticastLock("c2rs-lan")` on the current Android activity.
        pub fn acquire() -> Result<Self> {
            let app = crate::app::android_app().context("AndroidApp not initialized")?;
            let vm = app.vm_as_ptr().cast::<JavaVM>();
            let activity = app.activity_as_ptr().cast::<jni_sys::_jobject>();
            if vm.is_null() || activity.is_null() {
                bail!("Android JavaVM or Activity pointer is null");
            }
            // SAFETY: `vm` and `activity` are valid for the lifetime of `AndroidApp`.
            unsafe { acquire_lock(vm, activity) }
        }
    }

    impl Drop for MulticastLock {
        fn drop(&mut self) {
            if self.vm.is_null() || self.lock.is_null() {
                return;
            }
            // SAFETY: `self.vm` and `self.lock` (a JNI global ref) remain valid until `DeleteGlobalRef`.
            unsafe {
                release_lock(self.vm, self.lock);
            }
            self.lock = null_mut();
        }
    }

    unsafe fn with_env<T>(vm: *mut JavaVM, f: impl FnOnce(*mut JNIEnv) -> Result<T>) -> Result<T> {
        let mut env: *mut c_void = null_mut();
        let get_env = (**vm).v1_4.GetEnv;
        let status = get_env(vm, &mut env, JNI_VERSION_1_6 as i32);
        let mut attached = false;
        if status == JNI_EDETACHED {
            let attach = (**vm).v1_4.AttachCurrentThread;
            let rc = attach(vm, &mut env, null_mut());
            if rc != JNI_OK || env.is_null() {
                bail!("JNI AttachCurrentThread failed ({rc})");
            }
            attached = true;
        } else if status != JNI_OK || env.is_null() {
            bail!("JNI GetEnv failed ({status})");
        }
        let result = f(env.cast::<JNIEnv>());
        if attached {
            let _ = ((**vm).v1_4.DetachCurrentThread)(vm);
        }
        result
    }

    unsafe fn check_exc(env: *mut JNIEnv, context: &str) -> Result<()> {
        let exc_check = (**env).v1_6.ExceptionCheck;
        if exc_check(env) {
            ((**env).v1_6.ExceptionClear)(env);
            bail!("Java exception during {context}");
        }
        Ok(())
    }

    unsafe fn method(
        env: *mut JNIEnv,
        class: jclass,
        name: &CStr,
        sig: &CStr,
    ) -> Result<jmethodID> {
        let get_method = (**env).v1_6.GetMethodID;
        let mid = get_method(env, class, name.as_ptr(), sig.as_ptr());
        check_exc(env, name.to_str().unwrap_or("GetMethodID"))?;
        if mid.is_null() {
            bail!("JNI method {:?} not found", name);
        }
        Ok(mid)
    }

    struct LocalRef {
        env: *mut JNIEnv,
        obj: jobject,
        del: unsafe extern "system" fn(*mut JNIEnv, jobject),
    }

    impl LocalRef {
        fn new(
            env: *mut JNIEnv,
            obj: jobject,
            del: unsafe extern "system" fn(*mut JNIEnv, jobject),
        ) -> Self {
            Self { env, obj, del }
        }

        fn as_ptr(&self) -> jobject {
            self.obj
        }
    }

    impl Drop for LocalRef {
        fn drop(&mut self) {
            if !self.obj.is_null() {
                // SAFETY: `self.env` is valid for the `with_env` scope and `self.obj` is a local ref.
                unsafe { (self.del)(self.env, self.obj) };
            }
        }
    }

    unsafe fn acquire_lock(vm: *mut JavaVM, activity: jobject) -> Result<MulticastLock> {
        with_env(vm, |env| {
            let get_class = (**env).v1_6.GetObjectClass;
            let del_local = (**env).v1_6.DeleteLocalRef;
            let new_str = (**env).v1_6.NewStringUTF;
            let call_obj = (**env).v1_6.CallObjectMethodA;
            let call_void = (**env).v1_6.CallVoidMethodA;
            let new_global = (**env).v1_6.NewGlobalRef;

            let act_cls = LocalRef::new(env, get_class(env, activity), del_local);
            check_exc(env, "GetObjectClass(activity)")?;
            let get_svc = method(
                env,
                act_cls.as_ptr(),
                c"getSystemService",
                c"(Ljava/lang/String;)Ljava/lang/Object;",
            )?;
            drop(act_cls);

            let wifi_str = LocalRef::new(env, new_str(env, c"wifi".as_ptr()), del_local);
            check_exc(env, "NewStringUTF(wifi)")?;
            let arg = [jvalue {
                l: wifi_str.as_ptr(),
            }];
            let wifi_mgr = LocalRef::new(
                env,
                call_obj(env, activity, get_svc, arg.as_ptr()),
                del_local,
            );
            drop(wifi_str);
            check_exc(env, "getSystemService(wifi)")?;
            if wifi_mgr.as_ptr().is_null() {
                bail!("WifiManager unavailable");
            }

            let wifi_cls = LocalRef::new(env, get_class(env, wifi_mgr.as_ptr()), del_local);
            check_exc(env, "GetObjectClass(WifiManager)")?;
            let create_lock = method(
                env,
                wifi_cls.as_ptr(),
                c"createMulticastLock",
                c"(Ljava/lang/String;)Landroid/net/wifi/WifiManager$MulticastLock;",
            )?;
            drop(wifi_cls);

            let tag_str = LocalRef::new(env, new_str(env, c"c2rs-lan".as_ptr()), del_local);
            check_exc(env, "NewStringUTF(c2rs-lan)")?;
            let tag_arg = [jvalue {
                l: tag_str.as_ptr(),
            }];
            let lock_local = LocalRef::new(
                env,
                call_obj(env, wifi_mgr.as_ptr(), create_lock, tag_arg.as_ptr()),
                del_local,
            );
            drop(tag_str);
            drop(wifi_mgr);
            check_exc(env, "createMulticastLock")?;
            if lock_local.as_ptr().is_null() {
                bail!("createMulticastLock returned null");
            }

            let lock_cls = LocalRef::new(env, get_class(env, lock_local.as_ptr()), del_local);
            check_exc(env, "GetObjectClass(MulticastLock)")?;
            let set_ref = method(env, lock_cls.as_ptr(), c"setReferenceCounted", c"(Z)V")?;
            let acquire = method(env, lock_cls.as_ptr(), c"acquire", c"()V")?;
            drop(lock_cls);

            let ref_arg = [jvalue { z: false }];
            call_void(env, lock_local.as_ptr(), set_ref, ref_arg.as_ptr());
            check_exc(env, "MulticastLock.setReferenceCounted")?;

            call_void(env, lock_local.as_ptr(), acquire, null_mut());
            check_exc(env, "MulticastLock.acquire")?;

            let lock_global = new_global(env, lock_local.as_ptr());
            drop(lock_local);
            if lock_global.is_null() {
                bail!("NewGlobalRef(MulticastLock) failed");
            }
            Ok(MulticastLock {
                vm,
                lock: lock_global,
            })
        })
    }

    unsafe fn release_lock(vm: *mut JavaVM, lock: jobject) {
        let _ = with_env(vm, |env| {
            let get_class = (**env).v1_6.GetObjectClass;
            let del_local = (**env).v1_6.DeleteLocalRef;
            let call_bool = (**env).v1_6.CallBooleanMethodA;
            let call_void = (**env).v1_6.CallVoidMethodA;
            let del_global = (**env).v1_6.DeleteGlobalRef;

            let lock_cls = get_class(env, lock);
            if !lock_cls.is_null() {
                if let Ok(is_held) = method(env, lock_cls, c"isHeld", c"()Z") {
                    let held = call_bool(env, lock, is_held, null_mut());
                    let _ = check_exc(env, "MulticastLock.isHeld");
                    if held {
                        if let Ok(release) = method(env, lock_cls, c"release", c"()V") {
                            call_void(env, lock, release, null_mut());
                            let _ = check_exc(env, "MulticastLock.release");
                        }
                    }
                }
                del_local(env, lock_cls);
            }
            del_global(env, lock);
            Ok(())
        });
    }
}

#[cfg(target_os = "android")]
pub use android_jni::MulticastLock;

/// No-op multicast lock guard on non-Android platforms.
#[cfg(not(target_os = "android"))]
#[derive(Debug, Default)]
pub struct MulticastLock;

#[cfg(not(target_os = "android"))]
impl MulticastLock {
    /// Acquires the platform multicast lock (no-op outside Android).
    pub fn acquire() -> anyhow::Result<Self> {
        Ok(Self)
    }
}

#[cfg(test)]
mod tests {
    use super::MulticastLock;

    #[test]
    fn desktop_multicast_lock_is_a_clean_noop() {
        MulticastLock::acquire().expect("acquire");
    }
}
