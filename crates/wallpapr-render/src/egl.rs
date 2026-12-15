//! A headless OpenGL ES 3.0 context on one chosen GPU.
//!
//! The context is made on the GBM platform from the chosen render node, so
//! only that node is opened: the NVIDIA GPU of a hybrid laptop is never
//! touched unless it is the device asked for.

use std::ffi::c_void;
use std::fs::File;
use std::os::fd::AsRawFd;
use std::path::Path;

use anyhow::{Context as _, anyhow, bail};
use glow::HasContext;
use khronos_egl as egl;

use crate::device::{DeviceInfo, list_devices, pick_device};

const PLATFORM_GBM_KHR: egl::Enum = 0x31D7;

type GbmCreateDevice = unsafe extern "C" fn(fd: i32) -> *mut c_void;
type GbmDeviceDestroy = unsafe extern "C" fn(dev: *mut c_void);

struct Gbm {
    lib: libloading::Library,
    device: *mut c_void,
    _file: File,
}

impl Drop for Gbm {
    fn drop(&mut self) {
        // SAFETY: `device` came from gbm_create_device in this library and is
        // destroyed once, after the EGL display using it is terminated.
        unsafe {
            if let Ok(destroy) = self.lib.get::<GbmDeviceDestroy>(b"gbm_device_destroy\0") {
                destroy(self.device);
            }
        }
    }
}

/// A current, surfaceless GLES 3.0 context.
pub struct HeadlessGl {
    gl: glow::Context,
    egl: egl::DynamicInstance<egl::EGL1_5>,
    display: egl::Display,
    context: egl::Context,
    device: DeviceInfo,
    _gbm: Gbm,
}

impl HeadlessGl {
    /// Creates a context on the device [`pick_device`] chooses.
    pub fn new(preferred: Option<&Path>) -> anyhow::Result<HeadlessGl> {
        let devices = list_devices();
        let idx =
            pick_device(&devices, preferred).ok_or_else(|| anyhow!("no GPU render node found"))?;
        let device = devices[idx].clone();
        let file = File::options()
            .read(true)
            .write(true)
            .open(&device.render_node)
            .with_context(|| format!("opening {}", device.render_node.display()))?;
        // SAFETY: loading the system's GBM library; the symbols are looked up
        // by their documented names and signatures.
        let gbm = unsafe {
            let lib = libloading::Library::new("libgbm.so.1").context("loading libgbm")?;
            let create = lib
                .get::<GbmCreateDevice>(b"gbm_create_device\0")
                .context("gbm_create_device")?;
            let dev = create(file.as_raw_fd());
            if dev.is_null() {
                bail!(
                    "gbm_create_device failed for {}",
                    device.render_node.display()
                );
            }
            Gbm {
                lib,
                device: dev,
                _file: file,
            }
        };
        // SAFETY: loading libEGL with its required EGL 1.5 entry points.
        let egl = unsafe { egl::DynamicInstance::<egl::EGL1_5>::load_required() }
            .map_err(|e| anyhow!("loading libEGL: {e}"))?;
        // SAFETY: the GBM device pointer is valid for the life of `gbm`.
        let display =
            unsafe { egl.get_platform_display(PLATFORM_GBM_KHR, gbm.device, &[egl::ATTRIB_NONE]) }
                .map_err(|e| anyhow!("eglGetPlatformDisplay: {e}"))?;
        egl.initialize(display)
            .map_err(|e| anyhow!("eglInitialize: {e}"))?;
        egl.bind_api(egl::OPENGL_ES_API)
            .map_err(|e| anyhow!("eglBindAPI: {e}"))?;
        let config = egl
            .choose_first_config(
                display,
                &[egl::RENDERABLE_TYPE, egl::OPENGL_ES3_BIT, egl::NONE],
            )
            .map_err(|e| anyhow!("eglChooseConfig: {e}"))?
            .ok_or_else(|| anyhow!("no GLES 3 config"))?;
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
            .map_err(|e| anyhow!("eglMakeCurrent: {e}"))?;
        // SAFETY: the context is current on this thread.
        let gl = unsafe {
            glow::Context::from_loader_function(|name| {
                egl.get_proc_address(name)
                    .map_or(std::ptr::null(), |f| f as *const c_void)
            })
        };
        tracing::debug!(node = %device.render_node.display(), driver = %device.driver, "headless GL context");
        Ok(HeadlessGl {
            gl,
            egl,
            display,
            context,
            device,
            _gbm: gbm,
        })
    }

    pub fn gl(&self) -> &glow::Context {
        &self.gl
    }

    pub fn device(&self) -> &DeviceInfo {
        &self.device
    }

    /// The pending GL error, if any.
    pub fn error(&self) -> Option<u32> {
        // SAFETY: the context is current.
        let e = unsafe { self.gl.get_error() };
        (e != glow::NO_ERROR).then_some(e)
    }

    /// Reads a framebuffer (`None` is the default one) as RGBA. Rows come in
    /// GL order, row 0 first; Wallpapr's scene canvases keep the top of the
    /// picture in row 0, so for them this is top row first.
    pub fn read_rgba(&self, fbo: Option<glow::Framebuffer>, w: u32, h: u32) -> image::RgbaImage {
        let mut buf = vec![0u8; w as usize * h as usize * 4];
        // SAFETY: the context is current and `buf` holds w*h RGBA pixels.
        unsafe {
            self.gl.bind_framebuffer(glow::READ_FRAMEBUFFER, fbo);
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
            self.gl.bind_framebuffer(glow::READ_FRAMEBUFFER, None);
        }
        image::RgbaImage::from_raw(w, h, buf).expect("buffer sized for the image")
    }
}

impl Drop for HeadlessGl {
    fn drop(&mut self) {
        let _ = self.egl.make_current(self.display, None, None, None);
        let _ = self.egl.destroy_context(self.display, self.context);
        let _ = self.egl.terminate(self.display);
    }
}
