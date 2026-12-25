// SPDX-License-Identifier: GPL-2.0-only
//! The app's hand-written JNI calls: jni-boundary.md (*The calls*, decision E2) names each, what
//! it does and what it throws. Each function here is one call into [`api`] and back; its doc gives
//! the `static native` Java method it implements. A panic on the calling thread is caught here
//! ([`caught`]) and poisons the engine (tools/android-glue); one in a call of `UiView` is caught in
//! [`crate::view`] and only ends the drawing.

use std::ffi::CStr;
#[cfg(any(target_os = "android", target_os = "linux"))]
use std::os::fd::BorrowedFd;
use std::panic::AssertUnwindSafe;
use std::ptr;

use abfs_android_glue::jni::{from_java, to_java};
use abfs_android_glue::{Priority, log};
use bcachefs_kernel::util::errno::Errno;
use jni_sys::{
    JNIEnv, jboolean, jbyte, jbyteArray, jclass, jfloat, jint, jlong, jlongArray, jmethodID,
    jobject, jobjectArray, jsize, jstring, jvalue,
};

use crate::api;
use crate::error::{AppError, Kind, Result};
use crate::rows::{EXTRA_ERROR, Table, Value};
use crate::view::gl::Gl;
use crate::view::{UI, Window};

/// The library's logcat tag.
const TAG: &CStr = c"abfs";

/// What a call throws.
#[derive(Clone, Copy)]
enum Throw {
    FileNotFound,
    Unsupported,
    Io,
    /// `ErrnoException(EIO)`, what `ProxyFileDescriptorCallback.onRead` may throw.
    Errno,
}

/// A Java exception is pending: the call returns at once.
struct Pending;

type Jni<T> = std::result::Result<T, Pending>;

/// The JNI functions of @env, and the checks after each call.
struct Env(*mut JNIEnv);

impl Env {
    /// The JVM's function table: Android's has every JNI 1.6 function.
    fn f(&self) -> &jni_sys::JNINativeInterface__1_6 {
        // SAFETY: @self.0 is the calling thread's JNIEnv (every caller's contract).
        unsafe { &(**self.0).v1_6 }
    }

    /// Err if a Java exception is pending.
    fn check(&self) -> Jni<()> {
        // SAFETY: a valid env.
        match unsafe { (self.f().ExceptionCheck)(self.0) } {
            false => Ok(()),
            true => Err(Pending),
        }
    }

    /// What Java has thrown here in @call goes to logcat, for a call that throws nothing.
    fn clear(&self, call: &str) {
        if self.check().is_err() {
            log(Priority::Error, &format!("{call}: Java has thrown"));
            // SAFETY: a valid env; both may be called with an exception pending.
            unsafe {
                (self.f().ExceptionDescribe)(self.0);
                (self.f().ExceptionClear)(self.0);
            }
        }
    }

    /// @p, or Err if it is null (then an exception is pending, or one is thrown here).
    fn non_null<T>(&self, p: *mut T) -> Jni<*mut T> {
        self.check()?;
        if p.is_null() {
            return Err(self.throw_plain(Throw::Io, "a JNI call gave null"));
        }
        Ok(p)
    }

    fn class(&self, name: &CStr) -> Jni<jclass> {
        // SAFETY: a valid env and a NUL-terminated class name.
        self.non_null(unsafe { (self.f().FindClass)(self.0, name.as_ptr()) })
    }

    fn method(&self, class: jclass, name: &CStr, sig: &CStr) -> Jni<jmethodID> {
        // SAFETY: a valid env and class, NUL-terminated name and signature.
        self.non_null(unsafe { (self.f().GetMethodID)(self.0, class, name.as_ptr(), sig.as_ptr()) })
    }

    fn string(&self, s: &str) -> Jni<jstring> {
        // SAFETY: a valid env with no exception pending (callers check before).
        self.non_null(unsafe { to_java(self.0, s) })
    }

    fn new_object(&self, class: jclass, ctor: jmethodID, args: &[jvalue]) -> Jni<jobject> {
        // SAFETY: @ctor is a constructor of @class whose parameters @args match.
        self.non_null(unsafe { (self.f().NewObjectA)(self.0, class, ctor, args.as_ptr()) })
    }

    fn drop_local(&self, obj: jobject) {
        if !obj.is_null() {
            // SAFETY: @obj is a local reference of this call.
            unsafe { (self.f().DeleteLocalRef)(self.0, obj) };
        }
    }

    /// A new `long[]` of @values.
    fn longs(&self, values: [jlong; 2]) -> Jni<jlongArray> {
        // SAFETY: a valid env with no exception pending (callers check before).
        let arr = self.non_null(unsafe { (self.f().NewLongArray)(self.0, 2) })?;
        // SAFETY: @arr holds 2 longs, @values is 2 longs.
        unsafe { (self.f().SetLongArrayRegion)(self.0, arr, 0, 2, values.as_ptr()) };
        self.check()?;
        Ok(arr)
    }

    /// @what thrown as an `IOException` from here, for a failure of the JNI calls themselves.
    fn throw_plain(&self, t: Throw, what: &str) -> Pending {
        self.throw(t, &AppError::new(Kind::Internal, what));
        Pending
    }

    /// @e logged and thrown as @t, unless an exception is pending already.
    fn throw(&self, t: Throw, e: &AppError) {
        e.log();
        if self.check().is_err() {
            return;
        }
        // Err: building the exception threw one of its own (an `OutOfMemoryError`, a missing
        // class). That one is pending and is what Java sees: a failure too, so nothing is lost.
        if let Err(Pending) = self.try_throw(t, &e.to_string()) {
            log(
                Priority::Error,
                "the exception above could not be built; Java gets the one pending instead",
            );
        }
    }

    fn try_throw(&self, t: Throw, msg: &str) -> Jni<()> {
        let (name, sig): (&CStr, &CStr) = match t {
            Throw::FileNotFound => (c"java/io/FileNotFoundException", c"(Ljava/lang/String;)V"),
            Throw::Unsupported => (
                c"java/lang/UnsupportedOperationException",
                c"(Ljava/lang/String;)V",
            ),
            Throw::Io => (c"java/io/IOException", c"(Ljava/lang/String;)V"),
            Throw::Errno => (c"android/system/ErrnoException", c"(Ljava/lang/String;I)V"),
        };
        let class = self.class(name)?;
        let ctor = self.method(class, c"<init>", sig)?;
        let text = self.string(msg)?;
        // `ErrnoException`'s errno: `OsConstants.EIO`, Linux's, from the engine.
        let eio = jint::from(Errno::EIO.get());
        let args = [jvalue { l: text }, jvalue { i: eio }];
        let n = if matches!(t, Throw::Errno) { 2 } else { 1 };
        let exception = self.new_object(class, ctor, &args[..n])?;
        // SAFETY: @exception is a Throwable.
        unsafe { (self.f().Throw)(self.0, exception) };
        Ok(())
    }

    /// The Java string @s, @what in errors, which are of @kind (null or not valid UTF-16).
    fn rust_string(&self, s: jstring, what: &str, kind: Kind) -> Result<String> {
        // SAFETY: a valid env with no exception pending; @s is null or a string (the JVM's).
        unsafe { from_java(self.0, s, what) }.map_err(|e| AppError::new(kind, e))
    }

    /// The projection @arr: None if null.
    fn strings(&self, arr: jobjectArray) -> Jni<Result<Option<Vec<String>>>> {
        if arr.is_null() {
            return Ok(Ok(None));
        }
        // SAFETY: @arr is a String[] (the native method's signature).
        let len = unsafe { (self.f().GetArrayLength)(self.0, arr) };
        let mut out = Vec::with_capacity(usize::try_from(len).unwrap_or(0));
        for i in 0..len {
            // SAFETY: @i is below the array's length.
            let s = unsafe { (self.f().GetObjectArrayElement)(self.0, arr, i) };
            self.check()?;
            let column = self.rust_string(s, "projection column", Kind::Unsupported);
            self.drop_local(s);
            match column {
                Ok(c) => out.push(c),
                Err(e) => return Ok(Err(e)),
            }
        }
        Ok(Ok(Some(out)))
    }

    /// @n as the length of an array.
    fn length(&self, n: usize) -> Jni<jsize> {
        jsize::try_from(n).map_err(|_| self.throw_plain(Throw::Io, "a table too large"))
    }

    /// A new `String[]` of @strings.
    fn string_array(&self, strings: &[impl AsRef<str>]) -> Jni<jobjectArray> {
        let class = self.class(c"java/lang/String")?;
        let len = self.length(strings.len())?;
        // SAFETY: a valid env and class; null initial elements.
        let array = self
            .non_null(unsafe { (self.f().NewObjectArray)(self.0, len, class, ptr::null_mut()) })?;
        for (i, string) in strings.iter().enumerate() {
            let s = self.string(string.as_ref())?;
            // SAFETY: @i is below the array's length; @s is a String.
            unsafe { (self.f().SetObjectArrayElement)(self.0, array, i as jsize, s) };
            self.drop_local(s);
            self.check()?;
        }
        Ok(array)
    }

    /// @warning as the [`EXTRA_ERROR`] of @cursor, a `MatrixCursor` (its class @matrix).
    fn warn(&self, matrix: jclass, cursor: jobject, warning: &str) -> Jni<()> {
        let bundle = self.class(c"android/os/Bundle")?;
        let ctor = self.method(bundle, c"<init>", c"()V")?;
        let sig = c"(Ljava/lang/String;Ljava/lang/String;)V";
        let put = self.method(bundle, c"putString", sig)?;
        let set = self.method(matrix, c"setExtras", c"(Landroid/os/Bundle;)V")?;
        let extras = self.new_object(bundle, ctor, &[])?;
        let (key, text) = (self.string(EXTRA_ERROR)?, self.string(warning)?);
        let args = [jvalue { l: key }, jvalue { l: text }];
        // SAFETY: `Bundle.putString(String, String)` on a Bundle.
        unsafe { (self.f().CallVoidMethodA)(self.0, extras, put, args.as_ptr()) };
        self.check()?;
        let args = [jvalue { l: extras }];
        // SAFETY: `MatrixCursor.setExtras(Bundle)` on a MatrixCursor.
        unsafe { (self.f().CallVoidMethodA)(self.0, cursor, set, args.as_ptr()) };
        self.check()
    }

    /// @t as a new `MatrixCursor`.
    fn cursor(&self, t: &Table) -> Jni<jobject> {
        let columns = self.string_array(&t.columns)?;
        let matrix = self.class(c"android/database/MatrixCursor")?;
        let ctor = self.method(matrix, c"<init>", c"([Ljava/lang/String;)V")?;
        let cursor = self.new_object(matrix, ctor, &[jvalue { l: columns }])?;
        self.drop_local(columns);
        let add_row = self.method(matrix, c"addRow", c"([Ljava/lang/Object;)V")?;
        let object_class = self.class(c"java/lang/Object")?;
        let long_class = self.class(c"java/lang/Long")?;
        // SAFETY: a valid env and class, NUL-terminated name and signature.
        let value_of = self.non_null(unsafe {
            (self.f().GetStaticMethodID)(
                self.0,
                long_class,
                c"valueOf".as_ptr(),
                c"(J)Ljava/lang/Long;".as_ptr(),
            )
        })?;
        for row in &t.rows {
            // SAFETY: a valid env and class; null initial elements.
            let cells = self.non_null(unsafe {
                (self.f().NewObjectArray)(
                    self.0,
                    self.length(row.len())?,
                    object_class,
                    ptr::null_mut(),
                )
            })?;
            for (i, v) in row.iter().enumerate() {
                let cell = match v {
                    Value::Null => continue,
                    Value::Str(s) => self.string(s)?,
                    // SAFETY: `Long.valueOf(long)`, a static method of @long_class.
                    Value::Long(n) => self.non_null(unsafe {
                        (self.f().CallStaticObjectMethodA)(
                            self.0,
                            long_class,
                            value_of,
                            [jvalue { j: *n as jlong }].as_ptr(),
                        )
                    })?,
                };
                // SAFETY: @i is below the array's length; @cell is an Object.
                unsafe { (self.f().SetObjectArrayElement)(self.0, cells, i as jsize, cell) };
                self.drop_local(cell);
                self.check()?;
            }
            // SAFETY: `MatrixCursor.addRow(Object[])` on a MatrixCursor.
            unsafe {
                (self.f().CallVoidMethodA)(self.0, cursor, add_row, [jvalue { l: cells }].as_ptr())
            };
            self.drop_local(cells);
            self.check()?;
        }
        if let Some(warning) = &t.warning {
            self.warn(matrix, cursor, warning)?;
        }
        Ok(cursor)
    }
}

/// @f on the calling thread, a panic in it `Internal` (and the engine poisoned).
fn caught<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    abfs_android_glue::caught(AssertUnwindSafe(f)).map_err(AppError::from)?
}

/// @table as a cursor, or its error thrown as @t; null when something is thrown.
fn cursor_or_throw(env: &Env, table: Result<Table>, t: Throw) -> jobject {
    match table {
        Ok(table) => env.cursor(&table).unwrap_or(ptr::null_mut()),
        Err(e) => {
            env.throw(t, &e);
            ptr::null_mut()
        }
    }
}

/// `UsbVolumes.open(int fd, String device): String`: the USB mass-storage device open on @fd
/// (the `UsbDeviceConnection`'s; Java keeps it and closes it after `close`), named by @device
/// (`UsbDevice.getDeviceName`), opened and registered; its root id. Throws `IOException`.
///
/// # Safety
/// Called by the JVM only: @env is the calling thread's JNIEnv, with no exception pending; @fd is
/// open for the whole call.
#[cfg(any(target_os = "android", target_os = "linux"))]
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_org_androidbcachefs_UsbVolumes_open(
    env: *mut JNIEnv,
    _class: jclass,
    fd: jint,
    device: jstring,
) -> jstring {
    abfs_android_glue::start(TAG);
    let env = Env(env);
    let root = env
        .rust_string(device, "USB device name", Kind::Internal)
        .and_then(|device| {
            if fd < 0 {
                return Err(AppError::new(
                    Kind::Io,
                    format!("usb:{device}: no descriptor ({fd})"),
                ));
            }
            // SAFETY: @fd is open for the whole call (this function's contract); only borrowed.
            let fd = unsafe { BorrowedFd::borrow_raw(fd) };
            caught(|| api::open_usb(fd, &device))
        });
    match root.map(|r| env.string(&r)) {
        Ok(Ok(s)) => s,
        Ok(Err(Pending)) => ptr::null_mut(),
        Err(e) => {
            env.throw(Throw::Io, &e);
            ptr::null_mut()
        }
    }
}

/// `UsbVolumes.close(String rootId)`: the volume closed and its root removed. Throws
/// `IOException` if no volume has that root.
///
/// # Safety
/// As [`Java_org_androidbcachefs_UsbVolumes_open`]'s, without the descriptor.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_org_androidbcachefs_UsbVolumes_close(
    env: *mut JNIEnv,
    _class: jclass,
    root_id: jstring,
) {
    abfs_android_glue::start(TAG);
    let env = Env(env);
    let closed = env
        .rust_string(root_id, "root id", Kind::Internal)
        .and_then(|root| caught(|| api::close(root)));
    if let Err(e) = closed {
        env.throw(Throw::Io, &e);
    }
}

/// `UsbVolumes.filesDir(String path)`: the app's files directory, told once, right after the library was
/// loaded and before any other call that could open a file: the settings kept there are read
/// ([`api::start`]). Throws nothing: without it the settings are the defaults, and a change of them says that
/// it is not saved.
///
/// # Safety
/// As [`Java_org_androidbcachefs_UsbVolumes_close`]'s; @path is null or a string.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_org_androidbcachefs_UsbVolumes_filesDir(
    env: *mut JNIEnv,
    _class: jclass,
    path: jstring,
) {
    abfs_android_glue::start(TAG);
    let started = Env(env)
        .rust_string(path, "files directory", Kind::Internal)
        .and_then(|path| {
            caught(|| {
                api::start(std::path::Path::new(&path));
                Ok(())
            })
        });
    if let Err(e) = started {
        e.log_of("filesDir");
    }
}

/// `DebugImageActivity.openImage(String filesDir, String name): String`, debug builds only
/// (decision E11, owner decision 2026-12-20; built with the feature `debug-image`, which the
/// release library lacks): the image file @name in @filesDir opened read-only and registered; the
/// text for the screen, its root id or the error. Throws nothing: errors are text. Then the full
/// report is written into @filesDir ([`api::write_report`]), also if @name is refused.
///
/// # Safety
/// As [`Java_org_androidbcachefs_UsbVolumes_close`]'s; @files_dir and @name are null or strings.
#[cfg(feature = "debug-image")]
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_org_androidbcachefs_DebugImageActivity_openImage(
    env: *mut JNIEnv,
    _class: jclass,
    files_dir: jstring,
    name: jstring,
) -> jstring {
    abfs_android_glue::start(TAG);
    let env = Env(env);
    let dir = env.rust_string(files_dir, "files directory", Kind::Internal);
    let opened = dir.clone().and_then(|dir| {
        let name = env.rust_string(name, "image name", Kind::Internal)?;
        caught(|| api::open_image(std::path::Path::new(&dir), &name))
            .map(|root| format!("Opened image:{name}: root {root}"))
    });
    let text = opened.unwrap_or_else(|e| {
        e.log();
        e.to_string()
    });
    if let Ok(dir) = dir
        && let Err(e) = caught(|| api::write_report(std::path::Path::new(&dir)))
    {
        e.log();
    }
    env.string(&text).unwrap_or(ptr::null_mut())
}

/// `MainActivity.status(): String`: the text for the screen. Throws nothing of its own.
///
/// # Safety
/// As [`Java_org_androidbcachefs_UsbVolumes_close`]'s.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_org_androidbcachefs_MainActivity_status(
    env: *mut JNIEnv,
    _class: jclass,
) -> jstring {
    abfs_android_glue::start(TAG);
    let env = Env(env);
    let text = caught(|| Ok(api::status())).unwrap_or_else(|e| e.to_string());
    env.string(&text).unwrap_or(ptr::null_mut())
}

/// `UsbVolumes.notOpened(String device, boolean allowed)`: the USB device @device is there and was
/// not opened, as the user did not allow it or Android gave no connection. Throws nothing.
///
/// # Safety
/// As [`Java_org_androidbcachefs_UsbVolumes_close`]'s; @device is null or a string.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_org_androidbcachefs_UsbVolumes_notOpened(
    env: *mut JNIEnv,
    _class: jclass,
    device: jstring,
    allowed: jboolean,
) {
    abfs_android_glue::start(TAG);
    let told = Env(env)
        .rust_string(device, "USB device name", Kind::Internal)
        .and_then(|device| {
            caught(|| {
                api::not_opened(&device, allowed);
                Ok(())
            })
        });
    if let Err(e) = told {
        e.log_of("notOpened");
    }
}

/// `UsbVolumes.worse(): boolean`: waits until a disk is known to be damaged or unread where that was not told
/// before, or more so ([`api::wait_for_worse`]); then the roots and the open folders are to be read
/// again. False: it cannot wait, now or later. Throws nothing.
///
/// # Safety
/// Called by the JVM only, on a thread that does nothing else.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_org_androidbcachefs_UsbVolumes_worse(
    _env: *mut JNIEnv,
    _class: jclass,
) -> jboolean {
    abfs_android_glue::start(TAG);
    caught(|| Ok(api::wait_for_worse(None))).unwrap_or_else(|e| {
        e.log_of("worse");
        false
    })
}

/// `DiskService.notice(): String[]`: waits until a notification is to be shown, changed or removed
/// ([`api::wait_for_notice`]), and gives it as [`Notice::to_java`](crate::notices::Notice::to_java) does.
/// Null: it cannot wait, now or later. Throws nothing.
///
/// # Safety
/// As [`Java_org_androidbcachefs_UsbVolumes_close`]'s; on a thread that does nothing else.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_org_androidbcachefs_DiskService_notice(
    env: *mut JNIEnv,
    _class: jclass,
) -> jobjectArray {
    abfs_android_glue::start(TAG);
    let notice = caught(|| Ok(api::wait_for_notice(None))).unwrap_or_else(|e| {
        e.log_of("notice");
        None
    });
    notice.map_or(ptr::null_mut(), |notice| {
        let env = Env(env);
        env.string_array(&notice.to_java()).unwrap_or_else(|_| {
            env.clear("notice");
            ptr::null_mut()
        })
    })
}

/// `DiskService.front(boolean inFront)`: whether the app's activity is on the screen ([`api::front`]).
/// Waits for nothing; throws nothing.
///
/// # Safety
/// Called by the JVM only.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_org_androidbcachefs_DiskService_front(
    _env: *mut JNIEnv,
    _class: jclass,
    in_front: jboolean,
) {
    abfs_android_glue::start(TAG);
    let told = caught(|| {
        api::front(in_front);
        Ok(())
    });
    if let Err(e) = told {
        e.log_of("front");
    }
}

/// `DiskService.answered()`: the user has answered whether the app may show notifications
/// ([`api::notices_answered`]). Throws nothing.
///
/// # Safety
/// Called by the JVM only.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_org_androidbcachefs_DiskService_answered(
    _env: *mut JNIEnv,
    _class: jclass,
) {
    abfs_android_glue::start(TAG);
    let told = caught(|| {
        api::notices_answered();
        Ok(())
    });
    if let Err(e) = told {
        e.log_of("answered");
    }
}

/// `UiView.created()`: the render thread has a new OpenGL context, and what lived in an earlier one
/// is gone. Throws nothing, as every call of `UiView`: if the screen cannot be drawn, the next frame
/// says so.
///
/// # Safety
/// Called by the JVM only, from `GLSurfaceView.Renderer.onSurfaceCreated`: that context is current
/// on this thread, and at each later `draw` from it.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_org_androidbcachefs_UiView_created(
    _env: *mut JNIEnv,
    _class: jclass,
) {
    abfs_android_glue::start(TAG);
    // SAFETY: this function's contract; `Ui` draws only on the thread of this call.
    UI.created(|| unsafe { Gl::new() });
}

/// `UiView.resumed()`: the app was started, or came back to the screen; before its next frame.
///
/// # Safety
/// Called by the JVM only.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_org_androidbcachefs_UiView_resumed(
    _env: *mut JNIEnv,
    _class: jclass,
) {
    abfs_android_glue::start(TAG);
    UI.resumed();
}

/// `UiView.window(float density, float fontScale, boolean night, int left, int top, int right,
/// int bottom)`: what Android says of the window; the last four are the pixels that the system's
/// bars and a cut-out cover.
///
/// # Safety
/// Called by the JVM only.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_org_androidbcachefs_UiView_window(
    _env: *mut JNIEnv,
    _class: jclass,
    density: jfloat,
    font_scale: jfloat,
    night: jboolean,
    left: jint,
    top: jint,
    right: jint,
    bottom: jint,
) {
    abfs_android_glue::start(TAG);
    let insets = [left, top, right, bottom];
    UI.window(Window::new(density, font_scale, night, insets));
}

/// `UiView.touch(int action, int pointer, float x, float y)`: a `MotionEvent`'s masked action, of
/// the pointer with this id, at this place in pixels.
///
/// # Safety
/// Called by the JVM only.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_org_androidbcachefs_UiView_touch(
    _env: *mut JNIEnv,
    _class: jclass,
    action: jint,
    pointer: jint,
    x: jfloat,
    y: jfloat,
) {
    abfs_android_glue::start(TAG);
    UI.touch(action, pointer, x, y);
}

/// `UiView.goBack(): boolean`: the system's Back; false if it leaves the app.
///
/// # Safety
/// Called by the JVM only.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_org_androidbcachefs_UiView_goBack(
    _env: *mut JNIEnv,
    _class: jclass,
) -> jboolean {
    abfs_android_glue::start(TAG);
    UI.back()
}

/// `UiView.draw(int width, int height): long`: a frame on the surface, of this size in pixels; then
/// as [`Next::to_java`](crate::view::Next::to_java): 0 to draw the next one at once, else in how many
/// milliseconds to ask `due`, less than 0 to show the plain text instead for good.
///
/// # Safety
/// Called by the JVM only, from `GLSurfaceView.Renderer.onDrawFrame`.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_org_androidbcachefs_UiView_draw(
    _env: *mut JNIEnv,
    _class: jclass,
    width: jint,
    height: jint,
) -> jlong {
    abfs_android_glue::start(TAG);
    UI.draw(width, height).to_java()
}

/// `UiView.due(): long`: whether a frame is due, in the same numbers as `draw`; draws nothing.
///
/// # Safety
/// Called by the JVM only.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_org_androidbcachefs_UiView_due(
    _env: *mut JNIEnv,
    _class: jclass,
) -> jlong {
    abfs_android_glue::start(TAG);
    UI.due().to_java()
}

/// `UiView.action(): String[]`: what the user pressed that Java has to do, once: its kind, what to
/// say if no app takes it, and what it is about; null if nothing waits.
///
/// # Safety
/// As [`Java_org_androidbcachefs_UsbVolumes_close`]'s.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_org_androidbcachefs_UiView_action(
    env: *mut JNIEnv,
    _class: jclass,
) -> jobjectArray {
    abfs_android_glue::start(TAG);
    let action = UI.action();
    action.map_or(ptr::null_mut(), |action| {
        let array = Env(env).string_array(&action);
        array.unwrap_or(ptr::null_mut())
    })
}

/// `Provider.roots(String[] projection): Cursor`: a row per open volume. Throws
/// `FileNotFoundException`.
///
/// # Safety
/// As [`Java_org_androidbcachefs_UsbVolumes_close`]'s; @projection is null or a `String[]`.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_org_androidbcachefs_Provider_roots(
    env: *mut JNIEnv,
    _class: jclass,
    projection: jobjectArray,
) -> jobject {
    abfs_android_glue::start(TAG);
    let env = Env(env);
    let Ok(projection) = env.strings(projection) else {
        return ptr::null_mut();
    };
    let table = projection.and_then(|p| caught(|| api::roots(p)));
    cursor_or_throw(&env, table, Throw::FileNotFound)
}

/// The query @call on the document @id in @projection, as a cursor; its error thrown as
/// `FileNotFoundException`.
fn query(
    env: &Env,
    id: jstring,
    projection: jobjectArray,
    call: fn(String, Option<Vec<String>>) -> Result<Table>,
) -> jobject {
    let Ok(projection) = env.strings(projection) else {
        return ptr::null_mut();
    };
    let table = env
        .rust_string(id, "document id", Kind::NotFound)
        .and_then(|id| projection.and_then(|p| caught(|| call(id, p))));
    cursor_or_throw(env, table, Throw::FileNotFound)
}

/// `Provider.document(String id, String[] projection): Cursor`: the document's row. Throws
/// `FileNotFoundException`.
///
/// # Safety
/// As [`Java_org_androidbcachefs_Provider_roots`]'s; @id is null or a string.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_org_androidbcachefs_Provider_document(
    env: *mut JNIEnv,
    _class: jclass,
    id: jstring,
    projection: jobjectArray,
) -> jobject {
    abfs_android_glue::start(TAG);
    query(&Env(env), id, projection, api::document)
}

/// `Provider.children(String id, String[] projection): Cursor`: the rows of the directory's
/// entries that are shown, and in the cursor's extras the warning that some may be missing. Throws
/// `FileNotFoundException`.
///
/// # Safety
/// As [`Java_org_androidbcachefs_Provider_document`]'s.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_org_androidbcachefs_Provider_children(
    env: *mut JNIEnv,
    _class: jclass,
    id: jstring,
    projection: jobjectArray,
) -> jobject {
    abfs_android_glue::start(TAG);
    query(&Env(env), id, projection, api::children)
}

/// `Provider.open(String id, String mode): long[]`: the regular file opened for a proxy
/// descriptor, `{handle, size}`; the handle is bound to this open of the volume (jni-boundary.md,
/// *Ownership*) and is freed by `Provider.release`. Throws `UnsupportedOperationException` for
/// any mode but `"r"`, else `FileNotFoundException`.
///
/// # Safety
/// As [`Java_org_androidbcachefs_Provider_document`]'s; @mode is null or a string.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_org_androidbcachefs_Provider_open(
    env: *mut JNIEnv,
    _class: jclass,
    id: jstring,
    mode: jstring,
) -> jlongArray {
    abfs_android_glue::start(TAG);
    let env = Env(env);
    let mode = env
        .rust_string(mode, "mode", Kind::Unsupported)
        .and_then(|m| api::check_mode(&m));
    if let Err(e) = mode {
        env.throw(Throw::Unsupported, &e);
        return ptr::null_mut();
    }
    let opened = env
        .rust_string(id, "document id", Kind::NotFound)
        .and_then(|id| {
            let opened = caught(|| api::open(id, "r"))?;
            match (jlong::try_from(opened.handle), jlong::try_from(opened.size)) {
                (Ok(handle), Ok(size)) => Ok((opened.handle, [handle, size])),
                _ => {
                    released(opened.handle);
                    Err(AppError::new(
                        Kind::Unsupported,
                        format!("a size of {} bytes", opened.size),
                    ))
                }
            }
        });
    match opened {
        Ok((handle, pair)) => env.longs(pair).unwrap_or_else(|Pending| {
            released(handle);
            ptr::null_mut()
        }),
        Err(e) => {
            env.throw(Throw::FileNotFound, &e);
            ptr::null_mut()
        }
    }
}

/// The handle @handle freed, a failure only logged: for `Provider.release`, and for an open whose
/// handle cannot reach Java.
fn released(handle: u64) {
    if let Err(e) = caught(|| api::release(handle)) {
        e.log_of("release");
    }
}

/// `Provider.release(long handle)`: the handle of `Provider.open` freed
/// (`ProxyFileDescriptorCallback.onRelease`). Throws nothing: `onRelease` may not, and nothing is
/// left to do; a handle not open is logged.
///
/// # Safety
/// @env is the calling thread's JNIEnv.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_org_androidbcachefs_Provider_release(
    _env: *mut JNIEnv,
    _class: jclass,
    handle: jlong,
) {
    abfs_android_glue::start(TAG);
    match u64::try_from(handle) {
        Ok(handle) => released(handle),
        Err(_) => log(
            Priority::Error,
            &format!("release: handle {handle}: not open"),
        ),
    }
}

/// `Provider.isChild(String parentId, String id): boolean`: whether the document @id is the
/// document @parent_id or below it (`isChildDocument`). Throws nothing: an id that is not ours is
/// false, and so is a failure of the call itself (an error logged), as Android then refuses the
/// tree access with a `SecurityException` of its own.
///
/// # Safety
/// As [`Java_org_androidbcachefs_Provider_document`]'s; @parent_id is null or a string.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_org_androidbcachefs_Provider_isChild(
    env: *mut JNIEnv,
    _class: jclass,
    parent_id: jstring,
    id: jstring,
) -> jboolean {
    abfs_android_glue::start(TAG);
    let env = Env(env);
    let child = env
        .rust_string(parent_id, "parent document id", Kind::NotFound)
        .and_then(|parent| {
            let id = env.rust_string(id, "document id", Kind::NotFound)?;
            caught(|| api::is_child(parent, id))
        });
    child.unwrap_or_else(|e| {
        e.log_of("isChild");
        false
    })
}

/// `Provider.read(long handle, long offset, int size, byte[] data): int`: up to @size bytes from
/// @offset of the document open as @handle into @data; the number, fewer only at its end. Throws
/// `ErrnoException(EIO)`, also for a handle whose volume has closed (jni-boundary.md,
/// *Ownership*).
///
/// # Safety
/// As [`Java_org_androidbcachefs_Provider_document`]'s; @data is null or a `byte[]`.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_org_androidbcachefs_Provider_read(
    env: *mut JNIEnv,
    _class: jclass,
    handle: jlong,
    offset: jlong,
    size: jint,
    data: jbyteArray,
) -> jint {
    abfs_android_glue::start(TAG);
    let env = Env(env);
    let room = if data.is_null() {
        -1
    } else {
        // SAFETY: @data is a byte[] (the native method's signature).
        unsafe { (env.f().GetArrayLength)(env.0, data) }
    };
    let read = (|| {
        let Ok(h) = u64::try_from(handle) else {
            return Err(AppError::new(
                Kind::NotFound,
                format!("handle {handle}: not open"),
            ));
        };
        let (Ok(at), Ok(len)) = (u64::try_from(offset), usize::try_from(size)) else {
            return Err(AppError::new(
                Kind::OutOfRange,
                format!("handle {h}: {size} bytes at {offset}"),
            ));
        };
        if size > room {
            return Err(AppError::new(
                Kind::OutOfRange,
                format!("handle {h}: {size} bytes into a buffer of {room}"),
            ));
        }
        caught(|| api::read(h, at, len))
    })();
    match read {
        Ok(bytes) => {
            // At most @size bytes: it fits a jint and @data.
            let n = bytes.len() as jsize;
            // SAFETY: @data holds at least @n bytes; @bytes is @n bytes long.
            unsafe {
                (env.f().SetByteArrayRegion)(env.0, data, 0, n, bytes.as_ptr().cast::<jbyte>())
            };
            n
        }
        Err(e) => {
            env.throw(Throw::Errno, &e);
            -1
        }
    }
}
