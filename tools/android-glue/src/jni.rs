// SPDX-License-Identifier: GPL-2.0-only
//! Java strings to Rust and back, for the hand-written JNI calls (jni-boundary.md).

use jni_sys::{JNIEnv, jsize, jstring};

/// The Java string @s, @what in errors, or an error if it is null or not valid UTF-16.
///
/// # Safety
/// @env is the JNIEnv of the calling thread, with no exception pending; @s is null or a string.
pub unsafe fn from_java(env: *mut JNIEnv, s: jstring, what: &str) -> Result<String, String> {
    if s.is_null() {
        return Err(format!("no {what} (null)"));
    }
    // SAFETY: @env points to the JVM's function table; Android's has every JNI 1.6 function.
    let jni = unsafe { (**env).v1_2 };
    // SAFETY: a valid env and string.
    let len = unsafe { (jni.GetStringLength)(env, s) };
    let mut units =
        vec![0u16; usize::try_from(len).map_err(|_| "a negative string length".to_string())?];
    // SAFETY: @units has room for the string's @len UTF-16 units.
    unsafe { (jni.GetStringRegion)(env, s, 0, len, units.as_mut_ptr()) };
    String::from_utf16(&units).map_err(|e| format!("the {what} is not valid UTF-16: {e}"))
}

/// A new Java string holding @s; null with the JVM's exception pending if it has no memory for it.
///
/// # Safety
/// As [`from_java`].
pub unsafe fn to_java(env: *mut JNIEnv, s: &str) -> jstring {
    let units: Vec<u16> = s.encode_utf16().collect();
    let Ok(len) = jsize::try_from(units.len()) else {
        // SAFETY: as this function's.
        return unsafe {
            to_java(
                env,
                &format!(
                    "a result of {} UTF-16 units is too large for a Java string",
                    units.len()
                ),
            )
        };
    };
    // SAFETY: @env points to the JVM's function table, which has every JNI 1.1 function.
    let jni = unsafe { (**env).v1_1 };
    // SAFETY: a valid env, and @units holds @len UTF-16 units.
    unsafe { (jni.NewString)(env, units.as_ptr(), len) }
}
