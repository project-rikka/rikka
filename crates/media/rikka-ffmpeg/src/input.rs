use std::ffi::{CStr, CString};
use std::path::Path;
use std::ptr;

use crate::avcodec::AVCodec;
use crate::avformat::{self, AVFormatContext, AVStream};
use crate::avutil::{self, AVMediaType};
use crate::codec_context::MAX_PIXELS;
use crate::confinement::Confinement;
use crate::error::{Error, Result, av_err, check};
use crate::interrupt::Interrupt;
use crate::io::{ByteSource, CustomIo};
use crate::options::Options;
use crate::packet::Packet;
use crate::path::file_url;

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
        Self::begin(
            ptr::null_mut(),
            Some(&file_url(path)?),
            Confinement::File.options()?,
            None,
            None,
        )
    }

    pub fn open_remote(
        url: &str,
        headers: &[(String, String)],
        interrupt: &Interrupt,
    ) -> Result<Self> {
        let url = CString::new(url).map_err(|_| Error::Unsupported("url contains NUL".into()))?;
        let mut options = Confinement::Web.options()?;
        for (key, value) in NETWORK {
            options.set(key, value)?;
        }
        if let Some(headers) = header_block(headers)? {
            options.set(c"headers", &headers)?;
        }
        let ctx = allocated()?;
        unsafe { (*ctx).interrupt_callback = interrupt.callback() };
        Self::begin(ctx, Some(&url), options, None, Some(interrupt.clone()))
    }

    pub fn open_source(source: Box<dyn ByteSource>, name: Option<&CStr>) -> Result<Self> {
        let arriving = source.byte_len().is_none();
        let io = CustomIo::new(source)?;
        let options = Confinement::Handed.options()?;
        let ctx = allocated()?;
        unsafe {
            (*ctx).pb = io.as_ptr();
            (*ctx).flags |= avformat::AVFMT_FLAG_CUSTOM_IO;
            if arriving {
                (*ctx).max_probe_packets = ARRIVING_PROBE_PACKETS;
                (*ctx).max_ts_probe = ARRIVING_PROBE_PACKETS;
            }
        }
        Self::begin(ctx, name, options, Some(io), None)
    }

    fn begin(
        mut ctx: *mut AVFormatContext,
        url: Option<&CStr>,
        mut options: Options,
        io: Option<CustomIo>,
        interrupt: Option<Interrupt>,
    ) -> Result<Self> {
        let url = url.map_or(ptr::null(), CStr::as_ptr);
        let status = unsafe {
            avformat::avformat_open_input(&mut ctx, url, ptr::null(), options.as_mut_ptr())
        };
        check("avformat_open_input", status)?;
        let input = Self {
            ctx,
            io,
            _interrupt: interrupt,
        };
        input.examine()?;
        Ok(input)
    }

    fn examine(&self) -> Result<()> {
        let mut options = Vec::new();
        for _ in self.streams() {
            let mut bounded = Options::new();
            bounded.set_text(c"max_pixels", MAX_PIXELS.to_string())?;
            options.push(bounded);
        }
        let status = unsafe {
            avformat::avformat_find_stream_info(self.ctx, Options::slice_as_mut_ptr(&mut options))
        };
        check("avformat_find_stream_info", status).map(drop)
    }

    pub fn as_ptr(&self) -> *mut AVFormatContext {
        self.ctx
    }

    pub fn streams(&self) -> &[*mut AVStream] {
        let (streams, count) = unsafe { ((*self.ctx).streams, (*self.ctx).nb_streams) };
        match streams.is_null() {
            true => &[],
            false => unsafe { std::slice::from_raw_parts(streams, count as usize) },
        }
    }

    pub fn stream(&self, index: usize) -> &AVStream {
        unsafe { &*self.streams()[index] }
    }

    /// Names the most fitting stream of `kind`, beside the stream `related` when one is given.
    pub fn best_stream(&self, kind: AVMediaType, related: Option<usize>) -> Option<usize> {
        let related = related.and_then(|index| i32::try_from(index).ok());
        let found = unsafe {
            avformat::av_find_best_stream(
                self.ctx,
                kind,
                -1,
                related.unwrap_or(-1),
                ptr::null_mut(),
                0,
            )
        };
        usize::try_from(found).ok()
    }

    /// Names the most fitting stream of `kind` that this FFmpeg decodes, with its decoder.
    pub fn best_decodable(&self, kind: AVMediaType) -> Result<(usize, *const AVCodec)> {
        let mut decoder = ptr::null();
        let found =
            unsafe { avformat::av_find_best_stream(self.ctx, kind, -1, -1, &mut decoder, 0) };
        let code = match usize::try_from(found) {
            Ok(index) if !decoder.is_null() => return Ok((index, decoder)),
            Ok(_) => avutil::AVERROR_DECODER_NOT_FOUND,
            Err(_) => found,
        };
        Err(av_err("av_find_best_stream", code))
    }

    pub fn read_only(&mut self, index: usize) {
        for (other, stream) in self.streams().iter().enumerate() {
            if other != index {
                unsafe { (**stream).discard = crate::avcodec::AVDISCARD_ALL };
            }
        }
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

fn allocated() -> Result<*mut AVFormatContext> {
    let ctx = unsafe { avformat::avformat_alloc_context() };
    match ctx.is_null() {
        true => Err(Error::Unsupported("avformat_alloc_context failed".into())),
        false => Ok(ctx),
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
