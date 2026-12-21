use std::ffi::{CStr, CString};
use std::path::Path;
use std::ptr;

use crate::avformat::{self, AVFormatContext};
use crate::avutil::{self, AVDictionary};
use crate::error::{Error, Result, check};
use crate::interrupt::Interrupt;
use crate::io::{ByteSource, CustomIo};
use crate::packet::Packet;
use crate::path::c_path;

const ARRIVING_PROBE_PACKETS: core::ffi::c_int = 1;
const NETWORK: &[(&CStr, &CStr)] = &[
    (c"reconnect", c"1"),
    (c"reconnect_streamed", c"1"),
    (c"reconnect_on_network_error", c"1"),
    (c"reconnect_delay_max", c"4"),
    (c"rw_timeout", c"15000000"),
    (c"seg_max_retry", c"4"),
];

pub struct InputContext {
    ctx: *mut AVFormatContext,
    io: Option<CustomIo>,
    _interrupt: Option<Interrupt>,
}

unsafe impl Send for InputContext {}

impl InputContext {
    pub fn open(path: &Path) -> Result<Self> {
        let path = c_path(path)?;
        let mut ctx: *mut AVFormatContext = ptr::null_mut();
        let status = unsafe {
            avformat::avformat_open_input(&mut ctx, path.as_ptr(), ptr::null(), ptr::null_mut())
        };
        check("avformat_open_input", status)?;
        Ok(Self {
            ctx,
            io: None,
            _interrupt: None,
        })
    }

    pub fn open_remote(
        url: &str,
        headers: &[(String, String)],
        interrupt: &Interrupt,
    ) -> Result<Self> {
        let url = CString::new(url).map_err(|_| Error::Unsupported("url contains NUL".into()))?;
        let headers = header_block(headers)?;
        let mut ctx = unsafe { avformat::avformat_alloc_context() };
        if ctx.is_null() {
            return Err(Error::Unsupported("avformat_alloc_context failed".into()));
        }
        unsafe { (*ctx).interrupt_callback = interrupt.callback() };
        let mut options: *mut AVDictionary = ptr::null_mut();
        for (key, value) in NETWORK {
            unsafe { avutil::av_dict_set(&mut options, key.as_ptr(), value.as_ptr(), 0) };
        }
        if let Some(headers) = &headers {
            unsafe { avutil::av_dict_set(&mut options, c"headers".as_ptr(), headers.as_ptr(), 0) };
        }
        let status = unsafe {
            avformat::avformat_open_input(&mut ctx, url.as_ptr(), ptr::null(), &mut options)
        };
        unsafe { avutil::av_dict_free(&mut options) };
        check("avformat_open_input", status)?;
        Ok(Self {
            ctx,
            io: None,
            _interrupt: Some(interrupt.clone()),
        })
    }

    pub fn open_source(source: Box<dyn ByteSource>, name: Option<&CStr>) -> Result<Self> {
        let arriving = source.byte_len().is_none();
        let io = CustomIo::new(source)?;
        let mut ctx = unsafe { avformat::avformat_alloc_context() };
        if ctx.is_null() {
            return Err(Error::Unsupported("avformat_alloc_context failed".into()));
        }
        unsafe {
            (*ctx).pb = io.as_ptr();
            (*ctx).flags |= avformat::AVFMT_FLAG_CUSTOM_IO;
            if arriving {
                (*ctx).max_probe_packets = ARRIVING_PROBE_PACKETS;
                (*ctx).max_ts_probe = ARRIVING_PROBE_PACKETS;
            }
        }
        let name = name.map_or(ptr::null(), CStr::as_ptr);
        let status =
            unsafe { avformat::avformat_open_input(&mut ctx, name, ptr::null(), ptr::null_mut()) };
        check("avformat_open_input", status)?;
        Ok(Self {
            ctx,
            io: Some(io),
            _interrupt: None,
        })
    }

    pub fn as_ptr(&self) -> *mut AVFormatContext {
        self.ctx
    }

    /// Reads the next packet of any stream into `packet`, returning `false` at the end of the input.
    pub fn read_packet(&mut self, packet: &mut Packet) -> Result<bool> {
        let result = unsafe { avformat::av_read_frame(self.ctx, packet.as_mut_ptr()) };
        if result == avutil::AVERROR_EOF {
            return Ok(false);
        }
        check("av_read_frame", result)?;
        Ok(true)
    }
}

fn header_block(headers: &[(String, String)]) -> Result<Option<CString>> {
    if headers.is_empty() {
        return Ok(None);
    }
    let mut block = String::new();
    for (name, value) in headers {
        let unsafe_text = |text: &str| text.contains(['\r', '\n', '\0']);
        if name.is_empty() || name.contains(':') || unsafe_text(name) || unsafe_text(value) {
            return Err(Error::Unsupported(format!("invalid HTTP header {name:?}")));
        }
        block.push_str(name);
        block.push_str(": ");
        block.push_str(value);
        block.push_str("\r\n");
    }
    CString::new(block)
        .map(Some)
        .map_err(|_| Error::Unsupported("header contains NUL".into()))
}

impl std::fmt::Debug for InputContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InputContext")
            .field("ctx", &self.ctx)
            .field("custom_io", &self.io.is_some())
            .finish()
    }
}

impl Drop for InputContext {
    fn drop(&mut self) {
        unsafe { avformat::avformat_close_input(&mut self.ctx) };
    }
}
