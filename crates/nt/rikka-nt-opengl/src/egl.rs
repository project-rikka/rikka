use std::ffi::{CStr, CString, c_char, c_void};
use std::os::fd::{FromRawFd as _, OwnedFd};
use std::sync::OnceLock;

use rikka_nt_graphics::render_node;

pub(crate) type Raw = *mut c_void;

macro_rules! host {
    ($name:literal, fn($($argument:ty),*) $(-> $answer:ty)?) => {
        $crate::egl::display()
            .and_then(|display| display.address_of($name))
            .map(|address| unsafe {
                std::mem::transmute::<
                    *const (),
                    unsafe extern "C" fn($($argument),*) $(-> $answer)?,
                >(address)
            })
    };
}

pub(crate) use host;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Object(pub(crate) Raw);

unsafe impl Send for Object {}
unsafe impl Sync for Object {}

impl Object {
    pub(crate) const NONE: Self = Self(std::ptr::null_mut());

    pub(crate) fn is_none(self) -> bool {
        self.0.is_null()
    }
}

pub(crate) mod token {
    pub(crate) const NONE: i32 = 0x3038;
    pub(crate) const ALPHA_SIZE: i32 = 0x3021;
    pub(crate) const BLUE_SIZE: i32 = 0x3022;
    pub(crate) const GREEN_SIZE: i32 = 0x3023;
    pub(crate) const RED_SIZE: i32 = 0x3024;
    pub(crate) const DEPTH_SIZE: i32 = 0x3025;
    pub(crate) const STENCIL_SIZE: i32 = 0x3026;
    pub(crate) const SAMPLES: i32 = 0x3031;
    pub(crate) const SURFACE_TYPE: i32 = 0x3033;
    pub(crate) const PBUFFER_BIT: i32 = 0x0001;
    pub(crate) const MAX_PBUFFER_HEIGHT: i32 = 0x302a;
    pub(crate) const MAX_PBUFFER_PIXELS: i32 = 0x302b;
    pub(crate) const MAX_PBUFFER_WIDTH: i32 = 0x302c;
    pub(crate) const RENDERABLE_TYPE: i32 = 0x3040;
    pub(crate) const OPENGL_BIT: i32 = 0x0008;
    pub(crate) const COLOR_COMPONENT_TYPE: i32 = 0x3339;
    pub(crate) const COMPONENT_FIXED: i32 = 0x333a;
    pub(crate) const OPENGL_API: i32 = 0x30a2;
    pub(crate) const OPENGL_ES_API: i32 = 0x30a0;
    pub(crate) const HEIGHT: i32 = 0x3056;
    pub(crate) const WIDTH: i32 = 0x3057;
    pub(crate) const CONTEXT_MAJOR: i32 = 0x3098;
    pub(crate) const CONTEXT_MINOR: i32 = 0x30fb;
    pub(crate) const CONTEXT_FLAGS: i32 = 0x30fc;
    pub(crate) const CONTEXT_PROFILE: i32 = 0x30fd;
    pub(crate) const CONTEXT_RESET: i32 = 0x31bd;
    pub(crate) const LINUX_DMA_BUF: i32 = 0x3270;
    pub(crate) const LINUX_DRM_FOURCC: i32 = 0x3271;
    pub(crate) const PLANE_FD: i32 = 0x3272;
    pub(crate) const PLANE_OFFSET: i32 = 0x3273;
    pub(crate) const PLANE_PITCH: i32 = 0x3274;
    pub(crate) const PLANE_MODIFIER_LOW: i32 = 0x3443;
    pub(crate) const PLANE_MODIFIER_HIGH: i32 = 0x3444;
    pub(super) const PLATFORM_DEVICE: i32 = 0x313f;
    pub(super) const RENDER_NODE_FILE: i32 = 0x3377;
    pub(super) const NATIVE_FENCE: i32 = 0x3144;
}

macro_rules! library {
    ($($field:ident: $name:literal, fn($($argument:ty),*) -> $answer:ty;)*) => {
        pub(crate) struct Library {
            $($field: unsafe extern "C" fn($($argument),*) -> $answer,)*
            _file: libloading::Library,
        }

        impl Library {
            fn load() -> Option<Self> {
                const FILE: &str = "libEGL.so.1";
                let file = unsafe { libloading::Library::new(FILE) }
                    .inspect_err(|error| tracing::error!("failed to load EGL: {error:?}"))
                    .ok()?;
                let find: unsafe extern "C" fn(*const c_char) -> Raw =
                    unsafe { *file.get(b"eglGetProcAddress\0").ok()? };
                let find = |name: &CStr| {
                    let symbol = unsafe { file.get::<Raw>(name.to_bytes_with_nul()) };
                    let address = match symbol {
                        Ok(symbol) => *symbol,
                        Err(_) => unsafe { find(name.as_ptr()) },
                    };
                    if address.is_null() {
                        tracing::error!("EGL lacks {}", name.to_string_lossy());
                    }
                    (!address.is_null()).then_some(address)
                };
                Some(Self {
                    $($field: unsafe { std::mem::transmute::<Raw, unsafe extern "C" fn($($argument),*) -> $answer>(find($name)?) },)*
                    _file: file,
                })
            }
        }
    };
}

library! {
    get_proc_address: c"eglGetProcAddress", fn(*const c_char) -> Raw;
    get_error: c"eglGetError", fn() -> i32;
    query_devices: c"eglQueryDevicesEXT", fn(i32, *mut Raw, *mut i32) -> u32;
    query_device_string: c"eglQueryDeviceStringEXT", fn(Raw, i32) -> *const c_char;
    get_platform_display: c"eglGetPlatformDisplay", fn(i32, Raw, *const isize) -> Raw;
    initialize: c"eglInitialize", fn(Raw, *mut i32, *mut i32) -> u32;
    get_configs: c"eglGetConfigs", fn(Raw, *mut Raw, i32, *mut i32) -> u32;
    get_config_attribute: c"eglGetConfigAttrib", fn(Raw, Raw, i32, *mut i32) -> u32;
    bind_api: c"eglBindAPI", fn(i32) -> u32;
    create_context: c"eglCreateContext", fn(Raw, Raw, Raw, *const i32) -> Raw;
    destroy_context: c"eglDestroyContext", fn(Raw, Raw) -> u32;
    create_pbuffer: c"eglCreatePbufferSurface", fn(Raw, Raw, *const i32) -> Raw;
    destroy_surface: c"eglDestroySurface", fn(Raw, Raw) -> u32;
    make_current: c"eglMakeCurrent", fn(Raw, Raw, Raw, Raw) -> u32;
    create_image: c"eglCreateImage", fn(Raw, Raw, i32, Raw, *const isize) -> Raw;
    destroy_image: c"eglDestroyImage", fn(Raw, Raw) -> u32;
    create_sync: c"eglCreateSync", fn(Raw, i32, *const isize) -> Raw;
    destroy_sync: c"eglDestroySync", fn(Raw, Raw) -> u32;
    dup_fence: c"eglDupNativeFenceFDANDROID", fn(Raw, Raw) -> i32;
}

pub(crate) struct Display {
    library: Library,
    raw: Object,
}

#[derive(Clone, Copy, Debug, thiserror::Error)]
#[error("EGL failed: {0:#x}")]
pub(crate) struct Error(pub(crate) i32);

pub(crate) fn display() -> Option<&'static Display> {
    static DISPLAY: OnceLock<Option<Display>> = OnceLock::new();
    DISPLAY.get_or_init(Display::open).as_ref()
}

impl Display {
    fn open() -> Option<Self> {
        let library = Library::load()?;
        let device = device(&library)?;
        let raw = unsafe {
            (library.get_platform_display)(token::PLATFORM_DEVICE, device, std::ptr::null())
        };
        let mut version = [0; 2];
        let [major, minor] = &mut version;
        if raw.is_null() || unsafe { (library.initialize)(raw, major, minor) } == 0 {
            let error = unsafe { (library.get_error)() };
            tracing::error!("failed to connect to EGL: {error:#x}");
            return None;
        }
        Some(Self {
            library,
            raw: Object(raw),
        })
    }

    fn checked(&self, is_done: bool) -> Result<(), Error> {
        if is_done {
            Ok(())
        } else {
            Err(Error(unsafe { (self.library.get_error)() }))
        }
    }

    fn made(&self, raw: Raw) -> Result<Object, Error> {
        self.checked(!raw.is_null())?;
        Ok(Object(raw))
    }

    pub(crate) fn address_of(&self, name: &str) -> Option<*const ()> {
        let name = CString::new(name).ok()?;
        let address = unsafe { (self.library.get_proc_address)(name.as_ptr()) };
        (!address.is_null()).then_some(address.cast_const().cast())
    }

    pub(crate) fn configurations(&self) -> Vec<Object> {
        let mut count = 0;
        let get = self.library.get_configs;
        unsafe { get(self.raw.0, std::ptr::null_mut(), 0, &raw mut count) };
        let mut all = vec![std::ptr::null_mut(); count as usize];
        unsafe { get(self.raw.0, all.as_mut_ptr(), count, &raw mut count) };
        all.truncate(count as usize);
        all.into_iter().map(Object).collect()
    }

    pub(crate) fn attribute(&self, configuration: Object, attribute: i32) -> i32 {
        let mut value = 0;
        let get = self.library.get_config_attribute;
        unsafe { get(self.raw.0, configuration.0, attribute, &raw mut value) };
        value
    }

    pub(crate) fn context(
        &self,
        api: i32,
        shared: Object,
        attributes: &[i32],
    ) -> Result<Object, Error> {
        let mut attributes = attributes.to_vec();
        attributes.push(token::NONE);
        unsafe {
            self.checked((self.library.bind_api)(api) != 0)?;
            let raw = (self.library.create_context)(
                self.raw.0,
                std::ptr::null_mut(),
                shared.0,
                attributes.as_ptr(),
            );
            self.made(raw)
        }
    }

    pub(crate) fn destroy_context(&self, context: Object) {
        unsafe { (self.library.destroy_context)(self.raw.0, context.0) };
    }

    pub(crate) fn surface(&self, configuration: Object, size: [u32; 2]) -> Result<Object, Error> {
        let [width, height] = size.map(|side| side.max(1) as i32);
        let attributes = [token::WIDTH, width, token::HEIGHT, height, token::NONE];
        let make = self.library.create_pbuffer;
        self.made(unsafe { make(self.raw.0, configuration.0, attributes.as_ptr()) })
    }

    pub(crate) fn destroy_surface(&self, surface: Object) {
        unsafe { (self.library.destroy_surface)(self.raw.0, surface.0) };
    }

    pub(crate) fn make_current(
        &self,
        api: i32,
        draw: Object,
        read: Object,
        context: Object,
    ) -> Result<(), Error> {
        unsafe {
            self.checked((self.library.bind_api)(api) != 0)?;
            let is_current =
                (self.library.make_current)(self.raw.0, draw.0, read.0, context.0) != 0;
            self.checked(is_current)
        }
    }

    pub(crate) fn image(&self, attributes: &[isize]) -> Result<Object, Error> {
        let mut attributes = attributes.to_vec();
        attributes.push(token::NONE as isize);
        let raw = unsafe {
            (self.library.create_image)(
                self.raw.0,
                std::ptr::null_mut(),
                token::LINUX_DMA_BUF,
                std::ptr::null_mut(),
                attributes.as_ptr(),
            )
        };
        self.made(raw)
    }

    pub(crate) fn destroy_image(&self, image: Object) {
        unsafe { (self.library.destroy_image)(self.raw.0, image.0) };
    }

    pub(crate) fn fence(&self, flush: impl FnOnce()) -> Result<OwnedFd, Error> {
        let library = &self.library;
        let make = library.create_sync;
        let sync = unsafe { make(self.raw.0, token::NATIVE_FENCE, std::ptr::null()) };
        let sync = self.made(sync)?;
        flush();
        let file = unsafe { (library.dup_fence)(self.raw.0, sync.0) };
        unsafe { (library.destroy_sync)(self.raw.0, sync.0) };
        self.checked(file >= 0)?;
        Ok(unsafe { OwnedFd::from_raw_fd(file) })
    }
}

fn device(library: &Library) -> Option<Raw> {
    const LIMIT: usize = 32;
    let node = render_node()?;
    let mut devices = [std::ptr::null_mut(); LIMIT];
    let mut count = 0;
    let limit = LIMIT as i32;
    unsafe { (library.query_devices)(limit, devices.as_mut_ptr(), &raw mut count) };
    let is_wanted = |device: &&Raw| {
        let name = unsafe { (library.query_device_string)(**device, token::RENDER_NODE_FILE) };
        !name.is_null()
            && unsafe { CStr::from_ptr(name) }.to_string_lossy() == node.to_string_lossy()
    };
    let found = devices[..count as usize].iter().find(is_wanted).copied();
    if found.is_none() {
        tracing::error!(?node, "EGL does not know the graphics processor");
    }
    found
}
