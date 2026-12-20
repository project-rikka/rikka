use std::path::Path;
use std::time::Duration;

use crate::demux::Demuxer;
use crate::error::{Error, Result};
use crate::init;

const FALLBACK_FRAME_INTERVAL: Duration = Duration::from_micros(33_333);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VideoInfo {
    pub width: u32,
    pub height: u32,
    pub duration: Option<Duration>,
    pub frame_rate: f64,
    pub has_audio: bool,
}

impl VideoInfo {
    #[must_use]
    pub fn frame_interval(&self) -> Duration {
        match self.frame_rate > 0.0 {
            true => Duration::from_secs_f64(1.0 / self.frame_rate),
            false => FALLBACK_FRAME_INTERVAL,
        }
    }

    pub fn from_demuxer(demuxer: &Demuxer) -> Result<VideoInfo> {
        let parameters = demuxer.stream().codecpar;
        let (width, height) = unsafe { ((*parameters).width, (*parameters).height) };
        if width <= 0 || height <= 0 {
            return Err(Error::Unsupported(format!(
                "stream reports {width}x{height}"
            )));
        }
        Ok(VideoInfo {
            width: width as u32,
            height: height as u32,
            duration: demuxer
                .duration_us()
                .map(|us| Duration::from_micros(us as u64)),
            frame_rate: demuxer.frame_rate(),
            has_audio: demuxer.has_audio(),
        })
    }
}

pub fn probe(path: impl AsRef<Path>) -> Result<VideoInfo> {
    init::ensure()?;
    VideoInfo::from_demuxer(&Demuxer::open(path.as_ref())?)
}
