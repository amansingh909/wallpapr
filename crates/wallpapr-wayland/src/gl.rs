//! One OpenGL ES 3 context on the Wayland EGL platform, with a window
//! surface per screen.

use std::ffi::{CStr, c_char, c_void};

use anyhow::anyhow;
use glow::HasContext;
use khronos_egl as egl;
use wayland_egl::WlEglSurface;

const PLATFORM_WAYLAND_KHR: egl::Enum = 0x31D8;
const DEVICE_EXT: egl::Int = 0x322C;
const DRM_DEVICE_FILE_EXT: egl::Int = 0x3233;
const DRM_RENDER_NODE_FILE_EXT: egl::Int = 0x3377;

type QueryDisplayAttrib =
    unsafe extern "system" fn(egl::EGLDisplay, egl::Int, *mut egl::Attrib) -> egl::Boolean;
type QueryDeviceString = unsafe extern "system" fn(*mut c_void, egl::Int) -> *const c_char;

pub struct WindowGl {
    gl: glow::Context,
    egl: egl::DynamicInstance<egl::EGL1_5>,
    display: egl::Display,
    config: egl::Config,
    context: egl::Context,
}

impl WindowGl {
    /// Creates the display for a `wl_display` and a GLES 3.0 context,
    /// current without a surface.
    pub fn new(wl_display: *mut c_void) -> anyhow::Result<WindowGl> {
        // SAFETY: loading libEGL with its required EGL 1.5 entry points.
        let egl = unsafe { egl::DynamicInstance::<egl::EGL1_5>::load_required() }
            .map_err(|e| anyhow!("loading libEGL: {e}"))?;
        // SAFETY: `wl_display` is the live display of the connection, which
        // outlives this context.
        let display = unsafe {
            egl.get_platform_display(PLATFORM_WAYLAND_KHR, wl_display, &[egl::ATTRIB_NONE])
        }
        .map_err(|e| anyhow!("eglGetPlatformDisplay: {e}"))?;
        egl.initialize(display)
            .map_err(|e| anyhow!("eglInitialize: {e}"))?;
        egl.bind_api(egl::OPENGL_ES_API)
            .map_err(|e| anyhow!("eglBindAPI: {e}"))?;
        let config = egl
            .choose_first_config(
                display,
                &[
                    egl::RED_SIZE,
                    8,
                    egl::GREEN_SIZE,
                    8,
                    egl::BLUE_SIZE,
                    8,
                    egl::ALPHA_SIZE,
                    8,
                    egl::RENDERABLE_TYPE,
                    egl::OPENGL_ES3_BIT,
                    egl::SURFACE_TYPE,
                    egl::WINDOW_BIT,
                    egl::NONE,
                ],
            )
            .map_err(|e| anyhow!("eglChooseConfig: {e}"))?
            .ok_or_else(|| anyhow!("no RGBA8 GLES 3 window config"))?;
        let context = egl
            .create_context(
                display,
                config,
                None,
                &[
                    egl::CONTEXT_MAJOR_VERSION,
                    3,
                    egl::CONTEXT_MINOR_VERSION,
                    0,
                    egl::NONE,
                ],
            )
            .map_err(|e| anyhow!("eglCreateContext: {e}"))?;
        egl.make_current(display, None, None, Some(context))
            .map_err(|e| anyhow!("eglMakeCurrent without a surface: {e}"))?;
        // SAFETY: the context is current on this thread.
        let gl = unsafe {
            glow::Context::from_loader_function(|name| {
                egl.get_proc_address(name)
                    .map_or(std::ptr::null(), |f| f as *const c_void)
            })
        };
        Ok(WindowGl {
            gl,
            egl,
            display,
            config,
            context,
        })
    }

    pub fn gl(&self) -> &glow::Context {
        &self.gl
    }

    /// An EGL surface drawing into a `wl_egl_window`.
    pub fn create_surface(&self, window: &WlEglSurface) -> anyhow::Result<egl::Surface> {
        // SAFETY: the window pointer is valid while `window` lives; the
        // caller destroys the EGL surface before dropping it.
        unsafe {
            self.egl.create_window_surface(
                self.display,
                self.config,
                window.ptr() as egl::NativeWindowType,
                None,
            )
        }
        .map_err(|e| anyhow!("eglCreateWindowSurface: {e}"))
    }

    pub fn destroy_surface(&self, surface: egl::Surface) {
        let _ = self
            .egl
            .make_current(self.display, None, None, Some(self.context));
        let _ = self.egl.destroy_surface(self.display, surface);
    }

    /// Makes the context current on `surface`, or on no surface.
    pub fn make_current(&self, surface: Option<egl::Surface>) -> anyhow::Result<()> {
        self.egl
            .make_current(self.display, surface, surface, Some(self.context))
            .map_err(|e| anyhow!("eglMakeCurrent: {e}"))
    }

    /// Makes `surface` current and stops swaps from waiting for the screen;
    /// Wallpapr paces frames with frame callbacks.
    pub fn no_vsync(&self, surface: egl::Surface) -> anyhow::Result<()> {
        self.make_current(Some(surface))?;
        self.egl
            .swap_interval(self.display, 0)
            .map_err(|e| anyhow!("eglSwapInterval: {e}"))
    }

    pub fn swap(&self, surface: egl::Surface) -> anyhow::Result<()> {
        self.egl
            .swap_buffers(self.display, surface)
            .map_err(|e| anyhow!("eglSwapBuffers: {e}"))
    }

    /// Reads the bound default framebuffer, `w` by `h`, top row first.
    pub fn read_back(&self, w: u32, h: u32) -> image::RgbaImage {
        let mut buf = vec![0u8; w as usize * h as usize * 4];
        // SAFETY: the context is current and `buf` holds w*h RGBA pixels.
        unsafe {
            self.gl.bind_framebuffer(glow::READ_FRAMEBUFFER, None);
            self.gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
            self.gl.read_pixels(
                0,
                0,
                w as i32,
                h as i32,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelPackData::Slice(Some(&mut buf)),
            );
        }
        let img = image::RgbaImage::from_raw(w, h, buf).expect("buffer sized for the image");
        image::imageops::flip_vertical(&img)
    }

    /// The DRM node EGL renders on, through `EGL_EXT_device_query`.
    pub fn gpu_node(&self) -> Option<String> {
        let qda = self.egl.get_proc_address("eglQueryDisplayAttribEXT")?;
        let qds = self.egl.get_proc_address("eglQueryDeviceStringEXT")?;
        // SAFETY: the entry points have these signatures per the extension
        // spec; the display is initialized and the strings EGL returns
        // stay valid for the display's life.
        unsafe {
            let qda: QueryDisplayAttrib = std::mem::transmute(qda);
            let qds: QueryDeviceString = std::mem::transmute(qds);
            let mut device: egl::Attrib = 0;
            if qda(self.display.as_ptr(), DEVICE_EXT, &mut device) != egl::TRUE || device == 0 {
                return None;
            }
            for name in [DRM_RENDER_NODE_FILE_EXT, DRM_DEVICE_FILE_EXT] {
                let s = qds(device as *mut c_void, name);
                if !s.is_null() {
                    return Some(CStr::from_ptr(s).to_string_lossy().to_string());
                }
            }
            None
        }
    }

    /// The pending GL error, if any.
    pub fn error(&self) -> Option<u32> {
        // SAFETY: the context is current.
        let e = unsafe { self.gl.get_error() };
        (e != glow::NO_ERROR).then_some(e)
    }
}

impl Drop for WindowGl {
    fn drop(&mut self) {
        let _ = self.egl.make_current(self.display, None, None, None);
        let _ = self.egl.destroy_context(self.display, self.context);
        let _ = self.egl.terminate(self.display);
    }
}
