use std::ffi::CStr;
use std::path::Path;

use rikka_ffmpeg::avcodec;
use rikka_ffmpeg::avformat::{self, AVStream};
use rikka_ffmpeg::avutil::{self, AVMediaType};
use rikka_ffmpeg::{InputContext, Packet};

use crate::error::Result;

pub(crate) struct Source {
    ctx: InputContext,
    pub(crate) video: Option<usize>,
    pub(crate) audio: Option<usize>,
    pub(crate) start_us: i64,
    pub(crate) duration_us: Option<i64>,
}

impl Source {
    pub(crate) fn open(path: &Path) -> Result<Source> {
        let ctx = InputContext::open(path)?;
        let (start, duration) = unsafe { ((*ctx.as_ptr()).start_time, (*ctx.as_ptr()).duration) };
        let mut source = Source {
            ctx,
            video: None,
            audio: None,
            start_us: match start {
                avutil::AV_NOPTS_VALUE => 0,
                start => start,
            },
            duration_us: (duration != avutil::AV_NOPTS_VALUE && duration > 0).then_some(duration),
        };
        source.video = source
            .ctx
            .best_stream(avutil::AVMEDIA_TYPE_VIDEO, None)
            .filter(|index| !source.stream(*index).is_picture());
        source.audio = source
            .ctx
            .best_stream(avutil::AVMEDIA_TYPE_AUDIO, source.video);
        Ok(source)
    }

    pub(crate) fn streams(&self) -> usize {
        self.ctx.streams().len()
    }

    pub(crate) fn stream(&self, index: usize) -> &AVStream {
        self.ctx.stream(index)
    }

    pub(crate) fn metadata(&self) -> *const avutil::AVDictionary {
        unsafe { (*self.ctx.as_ptr()).metadata }
    }

    pub(crate) fn read(&mut self, packet: &mut Packet) -> Result<bool> {
        Ok(self.ctx.read_packet(packet)?)
    }
}

pub(crate) trait Described {
    fn kind(&self) -> AVMediaType;
    fn codec_name(&self) -> &'static str;
    fn is_picture(&self) -> bool;
}

impl Described for AVStream {
    fn kind(&self) -> AVMediaType {
        unsafe { (*self.codecpar).codec_type }
    }

    fn codec_name(&self) -> &'static str {
        let name = unsafe { avcodec::avcodec_get_name((*self.codecpar).codec_id) };
        match name.is_null() {
            true => "",
            false => unsafe { CStr::from_ptr(name) }.to_str().unwrap_or(""),
        }
    }

    fn is_picture(&self) -> bool {
        self.disposition & avformat::AV_DISPOSITION_ATTACHED_PIC != 0
    }
}
