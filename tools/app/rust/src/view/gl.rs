// SPDX-License-Identifier: GPL-2.0-only
//! The screens painted with OpenGL ES, by egui's own painter.

use std::ffi::{CStr, c_void};
use std::sync::Arc;

use abfs_ui::egui::{ClippedPrimitive, TexturesDelta};
use egui_glow::Painter;
use egui_glow::glow::{Context, HasContext, NO_ERROR};

use super::Paint;

/// Behind the system's bars: black, on which their light icons can be seen in both looks (the theme
/// in AndroidManifest.xml asks for light ones).
const BEHIND: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
/// The most errors of one frame that are looked at: OpenGL keeps a few, a lost context has no end
/// of them.
const ERRORS_MAX: usize = 8;

pub struct Gl {
    painter: Painter,
}

impl Gl {
    /// What paints with the OpenGL context that is current on this thread.
    ///
    /// # Safety
    /// A context of OpenGL ES 2 or later is current on the calling thread, and at every later use.
    pub unsafe fn new() -> Result<Gl, String> {
        // SAFETY: the context is current (this function's contract), and what `find` answers is the
        // function of that name or null.
        let gl = unsafe { Context::from_loader_function_cstr(find) };
        // The painter puts no `#define` before its shaders, asks the context for their version and
        // does not blur its colours.
        let painter = Painter::new(Arc::new(gl), "", None, false).map_err(|e| e.to_string())?;
        Ok(Gl { painter })
    }
}

impl Paint for Gl {
    fn max_texture_side(&self) -> usize {
        self.painter.max_texture_side()
    }

    fn paint(
        &mut self,
        size: [u32; 2],
        scale: f32,
        primitives: &[ClippedPrimitive],
        textures: &mut TexturesDelta,
    ) -> Result<(), String> {
        self.painter.clear(size, BEHIND);
        self.painter
            .paint_and_update_textures(size, scale, primitives, textures);
        let gl = self.painter.gl();
        // SAFETY: the context is current ([`Gl::new`]).
        let errors = std::iter::repeat_with(|| unsafe { gl.get_error() });
        let errors = errors.take(ERRORS_MAX).take_while(|e| *e != NO_ERROR);
        let errors: Vec<String> = errors.map(|e| format!("{e:#06x}")).collect();
        if errors.is_empty() {
            Ok(())
        } else {
            Err(format!("OpenGL error {}", errors.join(", ")))
        }
    }
}

/// The function of OpenGL ES with this name; null if there is none.
#[cfg(target_os = "android")]
fn find(name: &CStr) -> *const c_void {
    #[link(name = "EGL")]
    unsafe extern "C" {
        fn eglGetProcAddress(name: *const std::ffi::c_char) -> *const c_void;
    }
    // SAFETY: a NUL-terminated string that outlives the call.
    unsafe { eglGetProcAddress(name.as_ptr()) }
}

/// Only Android has a surface.
#[cfg(not(target_os = "android"))]
fn find(_name: &CStr) -> *const c_void {
    std::ptr::null()
}
