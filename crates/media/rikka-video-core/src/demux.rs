use std::path::Path;

use crate::error::{Result, check};
use rikka_ffmpeg::Packet;
use rikka_ffmpeg::avcodec::AVCodec;
use rikka_ffmpeg::avformat::{self, AVStream};
use rikka_ffmpeg::avutil::{self, AVRational};
use rikka_ffmpeg::{InputContext, Interrupt};

const NOMINAL: std::ops::RangeInclusive<f64> = 1.0..=240.0;

fn per_second(rate: AVRational) -> f64 {
    match rate.num > 0 && rate.den > 0 {
        true => f64::from(rate.num) / f64::from(rate.den),
        false => 0.0,
    }
}

pub struct Demuxer {
    ctx: InputContext,
    video: usize,
    decoder: *const AVCodec,
}

unsafe impl Send for Demuxer {}

impl Demuxer {
    #[must_use]
    pub fn supports_vulkan(&self) -> bool {
        unsafe { crate::decode::supports_vulkan(self.decoder) }
    }

    pub fn open(path: &Path) -> Result<Self> {
        Self::from_input(InputContext::open(path)?)
    }

    pub fn open_remote(
        url: &str,
        headers: &[(String, String)],
        interrupt: &Interrupt,
    ) -> Result<Self> {
        Self::from_input(InputContext::open_remote(url, headers, interrupt)?)
    }

    fn from_input(ctx: InputContext) -> Result<Self> {
        let (video, decoder) = ctx.best_decodable(avutil::AVMEDIA_TYPE_VIDEO)?;
        Ok(Self {
            ctx,
            video,
            decoder,
        })
    }

    pub fn decoder(&self) -> *const AVCodec {
        self.decoder
    }

    pub fn stream(&self) -> &AVStream {
        self.stream_at(self.video)
    }

    pub fn video_index(&self) -> usize {
        self.video
    }

    pub fn stream_count(&self) -> usize {
        self.ctx.streams().len()
    }

    pub fn stream_at(&self, index: usize) -> &AVStream {
        self.ctx.stream(index)
    }

    pub fn has_audio(&self) -> bool {
        (0..self.stream_count()).any(|index| {
            let parameters = self.stream_at(index).codecpar;
            !parameters.is_null()
                && unsafe { (*parameters).codec_type } == avutil::AVMEDIA_TYPE_AUDIO
        })
    }

    pub fn read_only_video(&mut self) {
        self.ctx.read_only(self.video);
    }

    pub fn metadata(&self) -> *const avutil::AVDictionary {
        unsafe { (*self.ctx.as_ptr()).metadata }
    }

    pub fn time_base(&self) -> AVRational {
        self.stream().time_base
    }

    pub fn start_us(&self) -> Option<i64> {
        let start = unsafe { (*self.ctx.as_ptr()).start_time };
        (start != avutil::AV_NOPTS_VALUE).then_some(start)
    }

    pub fn keyframe(&self, timestamp: i64, at_or_before: bool) -> Option<i64> {
        let flags = match at_or_before {
            true => avformat::AVSEEK_FLAG_BACKWARD,
            false => 0,
        };
        let stream = self.ctx.streams()[self.video];
        let entry =
            unsafe { avformat::avformat_index_get_entry_from_timestamp(stream, timestamp, flags) };
        (!entry.is_null()).then(|| unsafe { (*entry).timestamp })
    }

    pub fn duration_us(&self) -> Option<i64> {
        let duration = unsafe { (*self.ctx.as_ptr()).duration };
        (duration != avutil::AV_NOPTS_VALUE && duration > 0).then_some(duration)
    }

    pub fn frame_rate(&self) -> f64 {
        let stream = self.stream();
        let nominal = per_second(stream.r_frame_rate);
        match NOMINAL.contains(&nominal) {
            true => nominal,
            false => per_second(stream.avg_frame_rate),
        }
    }

    pub fn read(&mut self, packet: &mut Packet) -> Result<bool> {
        while self.read_any(packet)? {
            if packet.is_from(self.video) {
                return Ok(true);
            }
            packet.unref();
        }
        Ok(false)
    }

    pub fn read_any(&mut self, packet: &mut Packet) -> Result<bool> {
        Ok(self.ctx.read_packet(packet)?)
    }

    pub fn seek_us(&mut self, target_us: i64) -> Result<()> {
        self.seek_keyframe(target_us, avformat::AVSEEK_FLAG_BACKWARD)
    }

    pub fn seek_ahead_us(&mut self, target_us: i64) -> Result<()> {
        self.seek_keyframe(target_us, 0)
    }

    fn seek_keyframe(&mut self, target_us: i64, flags: core::ffi::c_int) -> Result<()> {
        let ts =
            unsafe { avutil::av_rescale_q(target_us, avutil::AV_TIME_BASE_Q, self.time_base()) };
        let result =
            unsafe { avformat::av_seek_frame(self.ctx.as_ptr(), self.video as i32, ts, flags) };
        check("av_seek_frame", result)?;
        Ok(())
    }
}

impl std::fmt::Debug for Demuxer {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Demuxer").finish_non_exhaustive()
    }
}
