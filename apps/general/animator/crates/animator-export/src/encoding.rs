use rikka_audio_decode::WavDepth;
use rikka_video::{Container, EncodeSpeed, EncoderChoice, RateMode, SoundFormat, VideoCodec};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameRate {
    numerator: u32,
    denominator: u32,
}

impl FrameRate {
    const fn whole(per_second: u32) -> Self {
        Self {
            numerator: per_second,
            denominator: 1,
        }
    }

    const fn ntsc(per_second: u32) -> Self {
        Self {
            numerator: per_second * 1000,
            denominator: 1001,
        }
    }

    pub fn numerator(self) -> u32 {
        self.numerator
    }

    pub fn denominator(self) -> u32 {
        self.denominator
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Video,
    Audio,
}

pub const FRAME_RATES: [(FrameRate, &str); 8] = [
    (FrameRate::ntsc(24), "23.976"),
    (FrameRate::whole(24), "24"),
    (FrameRate::whole(25), "25"),
    (FrameRate::ntsc(30), "29.97"),
    (FrameRate::whole(30), "30"),
    (FrameRate::whole(50), "50"),
    (FrameRate::ntsc(60), "59.94"),
    (FrameRate::whole(60), "60"),
];

pub const TARGETS: [(Target, &str); 2] = [(Target::Video, "video"), (Target::Audio, "audio")];

pub const WAV_DEPTHS: [(WavDepth, &str); 3] = [
    (WavDepth::Pcm16, "16"),
    (WavDepth::Pcm24, "24"),
    (WavDepth::Float32, "float"),
];

pub const SOUND_BITRATES: [u32; 4] = [128, 192, 256, 320];

pub const QUALITIES: std::ops::RangeInclusive<u8> = 1..=100;
pub const BITRATES: std::ops::RangeInclusive<u32> = 1..=500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Encoding {
    pub frame_rate: FrameRate,
    pub container: Container,
    pub codec: VideoCodec,
    pub encoder: EncoderChoice,
    pub speed: EncodeSpeed,
    pub rate: RateMode,
    pub quality: u8,
    pub bitrate: u32,
    pub sound: bool,
    pub sound_bitrate: u32,
    pub target: Target,
    pub sound_format: SoundFormat,
    pub wav_depth: WavDepth,
}

impl Encoding {
    pub fn extension(&self) -> &'static str {
        match self.target {
            Target::Video => self.container.extension(),
            Target::Audio => self.sound_format.extension(),
        }
    }

    pub fn mime_type(&self) -> &'static str {
        match self.target {
            Target::Video => self.container.mime_type(),
            Target::Audio => self.sound_format.mime_type(),
        }
    }
}

impl Default for Encoding {
    fn default() -> Self {
        Self {
            frame_rate: FrameRate::whole(30),
            container: Container::Mp4,
            codec: VideoCodec::H264,
            encoder: EncoderChoice::Auto,
            speed: EncodeSpeed::Balanced,
            rate: RateMode::Quality,
            quality: 80,
            bitrate: 20,
            sound: true,
            sound_bitrate: 256,
            target: Target::Video,
            sound_format: SoundFormat::Wav,
            wav_depth: WavDepth::Pcm24,
        }
    }
}

pub fn position<T: Copy + PartialEq>(table: &[(T, &str)], value: T) -> Option<usize> {
    table.iter().position(|(candidate, _)| *candidate == value)
}

pub fn name_of<T: Copy + PartialEq>(table: &[(T, &'static str)], value: T) -> &'static str {
    position(table, value).map_or(table[0].1, |at| table[at].1)
}

pub fn named<T: Copy>(table: &[(T, &str)], name: &str) -> Option<T> {
    table
        .iter()
        .find(|(_, candidate)| *candidate == name)
        .map(|(value, _)| *value)
}
