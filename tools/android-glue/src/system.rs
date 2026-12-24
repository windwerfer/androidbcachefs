// SPDX-License-Identifier: GPL-2.0-only
//! What Android says of itself without Java.

use std::ffi::CStr;

/// The most bytes of a property's value with its NUL (`PROP_VALUE_MAX`, `sys/system_properties.h`).
#[cfg(target_os = "android")]
const VALUE_MAX: usize = 92;

#[cfg(target_os = "android")]
unsafe extern "C" {
    fn __system_property_get(
        name: *const std::ffi::c_char,
        value: *mut std::ffi::c_char,
    ) -> std::ffi::c_int;
}

/// The system property @name; None if it is not set or this app may not read it.
#[cfg(target_os = "android")]
pub fn property(name: &CStr) -> Option<String> {
    let mut value = [0u8; VALUE_MAX];
    // SAFETY: @name ends with a NUL, and @value has room for the longest value and its NUL.
    unsafe { __system_property_get(name.as_ptr(), value.as_mut_ptr().cast()) };
    let value = CStr::from_bytes_until_nul(&value).ok()?;
    (!value.is_empty()).then(|| value.to_string_lossy().into_owned())
}

/// None: off Android there are none.
#[cfg(not(target_os = "android"))]
pub fn property(_name: &CStr) -> Option<String> {
    None
}
