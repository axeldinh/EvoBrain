//! "Share with Claude": export the running experiment as a report
//! (`evobrain_core::report`: summary.md, stats.csv, world.json) and hand it
//! to another app.
//!
//! * Android: the files go to Downloads/EvoBrain/<name>/ (through
//!   MediaStore, no permission needed) and the share sheet opens with them
//!   attached and the summary as text: pick Claude.
//! * Desktop: the files go to ~/Downloads/EvoBrain/<name>/, the summary is
//!   copied to the clipboard and the folder opens: drag the files into a
//!   Claude chat, or just paste the summary.

use evobrain_core::report::Report;

/// A save bigger than this is gzipped (Claude takes files up to ~30 MB).
const GZIP_ABOVE: usize = 20 << 20;

/// The files to write: (file name, MIME type, bytes).
pub fn files(r: &Report) -> Vec<(String, &'static str, Vec<u8>)> {
    let world = if r.world_json.len() > GZIP_ABOVE {
        use flate2::{write::GzEncoder, Compression};
        use std::io::Write;
        let mut gz = GzEncoder::new(Vec::new(), Compression::default());
        let _ = gz.write_all(r.world_json.as_bytes());
        (
            "world.json.gz".to_owned(),
            "application/gzip",
            gz.finish().unwrap_or_default(),
        )
    } else {
        (
            "world.json".to_owned(),
            "application/json",
            r.world_json.as_bytes().to_vec(),
        )
    };
    vec![
        (
            "summary.md".to_owned(),
            "text/markdown",
            r.summary.as_bytes().to_vec(),
        ),
        (
            "stats.csv".to_owned(),
            "text/csv",
            r.stats_csv.as_bytes().to_vec(),
        ),
        world,
    ]
}

/// Exports the report and opens a way to send it. Returns a short message
/// for the toast.
pub fn share(r: &Report) -> Result<String, String> {
    let files = files(r);
    platform::share(r, &files)
}

#[cfg(not(target_os = "android"))]
mod platform {
    use super::Report;
    use std::path::PathBuf;

    fn downloads() -> Option<PathBuf> {
        let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?;
        let d = PathBuf::from(home).join("Downloads");
        d.is_dir().then_some(d)
    }

    pub fn share(r: &Report, files: &[(String, &'static str, Vec<u8>)]) -> Result<String, String> {
        let base = downloads()
            .or_else(|| crate::save_dir().map(|d| d.join("exports")))
            .ok_or("No folder to write to")?;
        let dir = base.join("EvoBrain").join(&r.name);
        std::fs::create_dir_all(&dir).map_err(|e| format!("Could not export: {e}"))?;
        for (name, _, bytes) in files {
            std::fs::write(dir.join(name), bytes).map_err(|e| format!("Could not export: {e}"))?;
        }
        macroquad::miniquad::window::clipboard_set(&r.summary);
        let opener = if cfg!(target_os = "macos") {
            "open"
        } else if cfg!(windows) {
            "explorer"
        } else {
            "xdg-open"
        };
        let _ = std::process::Command::new(opener).arg(&dir).spawn();
        Ok("Exported to Downloads/EvoBrain, summary copied: drop the files into Claude".into())
    }
}

#[cfg(target_os = "android")]
mod platform {
    //! Raw JNI on framework classes only (no Java code of our own):
    //! MediaStore.Downloads for the files, an ACTION_SEND_MULTIPLE chooser
    //! for the share sheet. Every call is checked for a Java exception, so a
    //! failure (old Android, no share target…) becomes an error message.
    use super::Report;
    use macroquad::miniquad::native::android::{attach_jni_env, ndk_sys, ACTIVITY};
    use ndk_sys::{jobject, JNIEnv};
    use std::ffi::CString;

    struct Jni(*mut JNIEnv);

    type J<T> = Result<T, String>;

    impl Jni {
        unsafe fn check(&self, what: &str) -> J<()> {
            let env = self.0;
            if ((**env).ExceptionCheck.unwrap())(env) != 0 {
                ((**env).ExceptionDescribe.unwrap())(env);
                ((**env).ExceptionClear.unwrap())(env);
                return Err(format!("Share failed ({what})"));
            }
            Ok(())
        }

        unsafe fn string(&self, s: &str) -> J<jobject> {
            let env = self.0;
            let c = CString::new(s).map_err(|_| "bad text")?;
            let o = ((**env).NewStringUTF.unwrap())(env, c.as_ptr());
            self.check("string")?;
            Ok(o)
        }

        unsafe fn class(&self, name: &str) -> J<jobject> {
            let env = self.0;
            let c = CString::new(name).unwrap();
            let cls = ((**env).FindClass.unwrap())(env, c.as_ptr());
            self.check(name)?;
            Ok(cls)
        }

        unsafe fn method(&self, obj: jobject, name: &str, sig: &str) -> J<ndk_sys::jmethodID> {
            let env = self.0;
            let cls = ((**env).GetObjectClass.unwrap())(env, obj);
            let (n, s) = (CString::new(name).unwrap(), CString::new(sig).unwrap());
            let m = ((**env).GetMethodID.unwrap())(env, cls, n.as_ptr(), s.as_ptr());
            self.check(name)?;
            Ok(m)
        }

        unsafe fn new(&self, class: &str, sig: &str, args: &[jobject]) -> J<jobject> {
            let env = self.0;
            let cls = self.class(class)?;
            let s = CString::new(sig).unwrap();
            let ctor = ((**env).GetMethodID.unwrap())(env, cls, c"<init>".as_ptr(), s.as_ptr());
            self.check(class)?;
            let o = match args {
                [] => ((**env).NewObject.unwrap())(env, cls, ctor),
                [a] => ((**env).NewObject.unwrap())(env, cls, ctor, *a),
                _ => return Err("too many args".into()),
            };
            self.check(class)?;
            Ok(o)
        }

        /// Calls an object-returning (or void, result ignored) method with
        /// up to three object arguments.
        unsafe fn call(&self, obj: jobject, name: &str, sig: &str, a: &[jobject]) -> J<jobject> {
            let env = self.0;
            let m = self.method(obj, name, sig)?;
            let f = (**env).CallObjectMethod.unwrap();
            let r = match a {
                [] => f(env, obj, m),
                [x] => f(env, obj, m, *x),
                [x, y] => f(env, obj, m, *x, *y),
                [x, y, z] => f(env, obj, m, *x, *y, *z),
                _ => return Err("too many args".into()),
            };
            self.check(name)?;
            Ok(r)
        }

        unsafe fn call_void(&self, obj: jobject, name: &str, sig: &str, a: &[jobject]) -> J<()> {
            let env = self.0;
            let m = self.method(obj, name, sig)?;
            let f = (**env).CallVoidMethod.unwrap();
            match a {
                [] => f(env, obj, m),
                [x] => f(env, obj, m, *x),
                _ => return Err("too many args".into()),
            }
            self.check(name)
        }

        unsafe fn static_field(&self, class: &str, name: &str, sig: &str) -> J<jobject> {
            let env = self.0;
            let cls = self.class(class)?;
            let (n, s) = (CString::new(name).unwrap(), CString::new(sig).unwrap());
            let f = ((**env).GetStaticFieldID.unwrap())(env, cls, n.as_ptr(), s.as_ptr());
            self.check(name)?;
            let v = ((**env).GetStaticObjectField.unwrap())(env, cls, f);
            self.check(name)?;
            Ok(v)
        }
    }

    unsafe fn write_file(
        j: &Jni,
        resolver: jobject,
        collection: jobject,
        folder: &str,
        name: &str,
        mime: &str,
        bytes: &[u8],
    ) -> J<jobject> {
        let env = j.0;
        let put = "(Ljava/lang/String;Ljava/lang/String;)V";
        let cv = j.new("android/content/ContentValues", "()V", &[])?;
        for (k, v) in [
            ("_display_name", name),
            ("mime_type", mime),
            ("relative_path", folder),
        ] {
            let m = j.method(cv, "put", put)?;
            ((**env).CallVoidMethod.unwrap())(env, cv, m, j.string(k)?, j.string(v)?);
            j.check("put")?;
        }
        let uri = j.call(
            resolver,
            "insert",
            "(Landroid/net/Uri;Landroid/content/ContentValues;)Landroid/net/Uri;",
            &[collection, cv],
        )?;
        if uri.is_null() {
            return Err("Could not create the file in Downloads".into());
        }
        let out = j.call(
            resolver,
            "openOutputStream",
            "(Landroid/net/Uri;)Ljava/io/OutputStream;",
            &[uri],
        )?;
        if out.is_null() {
            return Err("Could not write to Downloads".into());
        }
        let write = j.method(out, "write", "([BII)V")?;
        const CHUNK: usize = 1 << 20;
        let arr = ((**env).NewByteArray.unwrap())(env, CHUNK as i32);
        j.check("buffer")?;
        for chunk in bytes.chunks(CHUNK) {
            ((**env).SetByteArrayRegion.unwrap())(
                env,
                arr,
                0,
                chunk.len() as i32,
                chunk.as_ptr() as *const i8,
            );
            ((**env).CallVoidMethod.unwrap())(env, out, write, arr, 0i32, chunk.len() as i32);
            j.check("write")?;
        }
        ((**env).DeleteLocalRef.unwrap())(env, arr);
        j.call_void(out, "close", "()V", &[])?;
        Ok(uri)
    }

    unsafe fn run(j: &Jni, r: &Report, files: &[(String, &'static str, Vec<u8>)]) -> J<String> {
        let env = j.0;
        let activity = ACTIVITY;
        let resolver = j.call(
            activity,
            "getContentResolver",
            "()Landroid/content/ContentResolver;",
            &[],
        )?;
        // MediaStore.Downloads exists from Android 10.
        let collection = j
            .static_field(
                "android/provider/MediaStore$Downloads",
                "EXTERNAL_CONTENT_URI",
                "Landroid/net/Uri;",
            )
            .map_err(|_| "Sharing needs Android 10 or newer".to_owned())?;
        let folder = format!("Download/EvoBrain/{}", r.name);
        let list = j.new("java/util/ArrayList", "()V", &[])?;
        let add = j.method(list, "add", "(Ljava/lang/Object;)Z")?;
        for (name, mime, bytes) in files {
            let uri = write_file(j, resolver, collection, &folder, name, mime, bytes)?;
            ((**env).CallBooleanMethod.unwrap())(env, list, add, uri);
            j.check("add")?;
        }

        let intent = j.new(
            "android/content/Intent",
            "(Ljava/lang/String;)V",
            &[j.string("android.intent.action.SEND_MULTIPLE")?],
        )?;
        let set_type = "(Ljava/lang/String;)Landroid/content/Intent;";
        j.call(intent, "setType", set_type, &[j.string("*/*")?])?;
        j.call(
            intent,
            "putParcelableArrayListExtra",
            "(Ljava/lang/String;Ljava/util/ArrayList;)Landroid/content/Intent;",
            &[j.string("android.intent.extra.STREAM")?, list],
        )?;
        let put_text = "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;";
        j.call(
            intent,
            "putExtra",
            put_text,
            &[
                j.string("android.intent.extra.TEXT")?,
                j.string(&r.summary)?,
            ],
        )?;
        j.call(
            intent,
            "putExtra",
            put_text,
            &[
                j.string("android.intent.extra.SUBJECT")?,
                j.string(&r.name)?,
            ],
        )?;
        // FLAG_GRANT_READ_URI_PERMISSION: the receiving app may read the files.
        let add_flags = j.method(intent, "addFlags", "(I)Landroid/content/Intent;")?;
        ((**env).CallObjectMethod.unwrap())(env, intent, add_flags, 1i32);
        j.check("addFlags")?;

        let intent_cls = j.class("android/content/Intent")?;
        let chooser_m = ((**env).GetStaticMethodID.unwrap())(
            env,
            intent_cls,
            c"createChooser".as_ptr(),
            c"(Landroid/content/Intent;Ljava/lang/CharSequence;)Landroid/content/Intent;".as_ptr(),
        );
        j.check("createChooser")?;
        let chooser = ((**env).CallStaticObjectMethod.unwrap())(
            env,
            intent_cls,
            chooser_m,
            intent,
            j.string("Share the experiment with…")?,
        );
        j.check("createChooser")?;
        j.call_void(
            activity,
            "startActivity",
            "(Landroid/content/Intent;)V",
            &[chooser],
        )?;
        Ok("Saved in Downloads/EvoBrain: pick Claude to send it".into())
    }

    pub fn share(r: &Report, files: &[(String, &'static str, Vec<u8>)]) -> Result<String, String> {
        // Keep the summary on the clipboard too: pasting it is enough for a quick look.
        macroquad::miniquad::window::clipboard_set(&r.summary);
        unsafe {
            let env = attach_jni_env();
            let j = Jni(env);
            // This thread never returns to Java: free the local references
            // made here when done.
            ((**env).PushLocalFrame.unwrap())(env, 256);
            let res = run(&j, r, files);
            ((**env).PopLocalFrame.unwrap())(env, std::ptr::null_mut());
            res
        }
    }
}
