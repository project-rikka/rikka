use std::ops::RangeInclusive;

use rikka_video::{Container, EncodeSpeed, EncoderChoice, RateMode, VideoCodec};
use video_editor_project::Format;

use super::picture::{FrameRate, Resolution};

const SMALL_SIDE: u32 = 720;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Preset {
    High,
    Standard,
    Small,
}

impl Preset {
    pub const ALL: [Preset; 3] = [Preset::High, Preset::Standard, Preset::Small];

    fn quality(self) -> u8 {
        match self {
            Preset::High => 90,
            Preset::Standard => 75,
            Preset::Small => 60,
        }
    }

    fn sound_bitrate(self) -> u32 {
        match self {
            Preset::High => 320,
            Preset::Standard => 256,
            Preset::Small => 128,
        }
    }

    fn resolution(self, format: Format) -> Resolution {
        match self {
            Preset::Small if format.width.min(format.height) > SMALL_SIDE => {
                Resolution::Short(SMALL_SIDE)
            }
            Preset::High | Preset::Standard | Preset::Small => Resolution::Project,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Video {
    pub container: Container,
    pub codec: VideoCodec,
    pub encoder: EncoderChoice,
    pub speed: EncodeSpeed,
    pub compression: RateMode,
    pub quality: u8,
    pub bitrate: u32,
    pub resolution: Resolution,
    pub frame_rate: FrameRate,
    pub sound: bool,
    pub sound_bitrate: u32,
}

impl Video {
    pub const QUALITIES: RangeInclusive<u8> = 1..=100;
    pub const BITRATES: RangeInclusive<u32> = 1..=500;

    #[must_use]
    pub fn with_preset(self, preset: Preset, format: Format) -> Video {
        Video {
            container: Container::Mp4,
            codec: VideoCodec::H264,
            compression: RateMode::Quality,
            quality: preset.quality(),
            resolution: preset.resolution(format),
            frame_rate: FrameRate::Project,
            sound: true,
            sound_bitrate: preset.sound_bitrate(),
            ..self
        }
    }

    #[must_use]
    pub fn preset(&self, format: Format) -> Option<Preset> {
        Preset::ALL
            .into_iter()
            .find(|preset| self.with_preset(*preset, format) == *self)
    }
}

impl Default for Video {
    fn default() -> Video {
        Video {
            container: Container::Mp4,
            codec: VideoCodec::H264,
            encoder: EncoderChoice::Auto,
            speed: EncodeSpeed::Balanced,
            compression: RateMode::Quality,
            quality: Preset::Standard.quality(),
            bitrate: 20,
            resolution: Resolution::Project,
            frame_rate: FrameRate::Project,
            sound: true,
            sound_bitrate: Preset::Standard.sound_bitrate(),
        }
    }
}
