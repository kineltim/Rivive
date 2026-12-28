//! Win32 EGL for the explicit Direct3D 11 renderer. Desktop GL stays on WGL.
use crate::{InstanceError, SurfaceError};
use alloc::{string::String, sync::Arc};
use core::ffi::c_void;
use khronos_egl as egl;
use libloading::os::windows as loader;
use std::sync::LazyLock;

struct Display {
    api: egl::DynamicInstance<egl::EGL1_4>,
    _gles: loader::Library,
    handle: egl::Display,
    config: egl::Config,
}

// EGL displays and configs are immutable handles shared between threads.
unsafe impl Send for Display {}
unsafe impl Sync for Display {}

fn error(e: impl core::fmt::Display) -> InstanceError {
    InstanceError::new(format!("ANGLE D3D11: {e}"))
}

impl Display {
    fn open() -> Result<Self, InstanceError> {
        let exe = std::env::current_exe().map_err(error)?;
        let dir = exe.with_file_name("angle");
        // Only resolve DLL dependencies from the package and System32.
        let load = |name: &str| unsafe {
            loader::Library::load_with_flags(
                dir.join(name),
                loader::LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | loader::LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        };
        let gles = load("libGLESv2.dll").map_err(error)?;
        let lib = load("libEGL.dll").map_err(error)?;
        let api = unsafe { egl::DynamicInstance::<egl::EGL1_4>::load_required_from(lib.into()) }
            .map_err(error)?;
        type GetDisplay = unsafe extern "system" fn(u32, *mut c_void, *const i32) -> *mut c_void;
        let proc = api
            .get_proc_address("eglGetPlatformDisplayEXT")
            .ok_or_else(|| error("missing EGL_EXT_platform_base"))?;
        // EGL_EXT_platform_base takes EGLint attributes, unlike EGL 1.5.
        let get: GetDisplay = unsafe { core::mem::transmute(proc) };
        const PLATFORM_ANGLE: u32 = 0x3202;
        const TYPE: i32 = 0x3203;
        const D3D11: i32 = 0x3208;
        const DEVICE_TYPE: i32 = 0x3209;
        const WARP: i32 = 0x320B;
        let attrs = if std::env::var("RIVIVE_DX11_WARP").as_deref() == Ok("1") {
            [TYPE, D3D11, DEVICE_TYPE, WARP, egl::NONE]
        } else {
            [TYPE, D3D11, egl::NONE, 0, 0]
        };
        let ptr = unsafe { get(PLATFORM_ANGLE, core::ptr::null_mut(), attrs.as_ptr()) };
        if ptr.is_null() {
            return Err(error("D3D11 display unavailable"));
        }
        let handle = unsafe { egl::Display::from_ptr(ptr) };
        api.initialize(handle).map_err(error)?;
        let config = api
            .choose_first_config(
                handle,
                &[
                    egl::SURFACE_TYPE,
                    egl::WINDOW_BIT | egl::PBUFFER_BIT,
                    egl::RENDERABLE_TYPE,
                    egl::OPENGL_ES3_BIT,
                    egl::RED_SIZE,
                    8,
                    egl::GREEN_SIZE,
                    8,
                    egl::BLUE_SIZE,
                    8,
                    egl::ALPHA_SIZE,
                    8,
                    egl::SAMPLE_BUFFERS,
                    0,
                    egl::NONE,
                ],
            )
            .map_err(error)?
            .ok_or_else(|| error("no ES3 RGBA8 configuration"))?;
        Ok(Self {
            api,
            _gles: gles,
            handle,
            config,
        })
    }
}

// EGL returns the same display across instances. Keep it initialized while
// any instance can use it, including concurrent offscreen capture.
static DISPLAY: LazyLock<Result<Display, String>> =
    LazyLock::new(|| Display::open().map_err(|e| format!("{e}")));

pub(super) struct Context {
    d: &'static Display,
    raw: egl::Context,
    buffer: egl::Surface,
}

// Context binding is serialized by the owning AdapterContext mutex.
unsafe impl Send for Context {}
unsafe impl Sync for Context {}

impl Context {
    pub fn new() -> Result<(Self, glow::Context), InstanceError> {
        let d = DISPLAY
            .as_ref()
            .map_err(|e| InstanceError::new(e.clone()))?;
        d.api.bind_api(egl::OPENGL_ES_API).map_err(error)?;
        let raw = d
            .api
            .create_context(
                d.handle,
                d.config,
                None,
                &[egl::CONTEXT_CLIENT_VERSION, 3, egl::NONE],
            )
            .map_err(error)?;
        let buffer = d
            .api
            .create_pbuffer_surface(
                d.handle,
                d.config,
                &[egl::WIDTH, 1, egl::HEIGHT, 1, egl::NONE],
            )
            .map_err(|e| {
                let _ = d.api.destroy_context(d.handle, raw);
                error(e)
            })?;
        let ctx = Self { d, raw, buffer };
        ctx.bind(None).map_err(error)?;
        let gl = unsafe {
            glow::Context::from_loader_function(|name| {
                d.api
                    .get_proc_address(name)
                    .map_or(core::ptr::null(), |f| f as *const _)
            })
        };
        ctx.unbind();
        Ok((ctx, gl))
    }

    pub fn raw(&self) -> *mut c_void {
        self.raw.as_ptr()
    }

    pub fn bind(&self, window: Option<&Window>) -> Result<(), egl::Error> {
        let target = Some(window.map_or(self.buffer, |w| w.surface));
        self.d
            .api
            .make_current(self.d.handle, target, target, Some(self.raw))
    }

    pub fn unbind(&self) {
        let _ = self.d.api.make_current(self.d.handle, None, None, None);
    }

    pub unsafe fn window(self: &Arc<Self>, hwnd: *mut c_void) -> Result<Window, InstanceError> {
        let d = self.d;
        let surface = unsafe { d.api.create_window_surface(d.handle, d.config, hwnd, None) }
            .map_err(error)?;
        Ok(Window {
            context: self.clone(),
            surface,
        })
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        let _ = self.d.api.destroy_surface(self.d.handle, self.buffer);
        let _ = self.d.api.destroy_context(self.d.handle, self.raw);
    }
}

pub(super) struct Window {
    context: Arc<Context>,
    surface: egl::Surface,
}

impl Window {
    pub fn interval(&self, vsync: bool) -> Result<(), SurfaceError> {
        let d = self.context.d;
        d.api
            .swap_interval(d.handle, i32::from(vsync))
            .map_err(|_| SurfaceError::Other("ANGLE swap interval failed"))
    }

    pub fn present(&self) -> Result<(), SurfaceError> {
        let d = self.context.d;
        d.api
            .swap_buffers(d.handle, self.surface)
            .map_err(|_| SurfaceError::Lost)
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        let d = self.context.d;
        let _ = d.api.destroy_surface(d.handle, self.surface);
    }
}
