use crate::encode::{EncodeSpeed, EncoderBackend, EncoderChoice, RateControl, VideoCodec};

const MEGA: u64 = 1_000_000;

fn named<T: Copy>(all: &[T], name: &str, name_of: impl Fn(T) -> &'static str) -> Option<T> {
    all.iter().copied().find(|value| name_of(*value) == name)
}

/// The file format a finished video is written in. `name` is the stable stored name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Container {
    #[default]
    Mp4,
    Mov,
    Mkv,
}

impl Container {
    pub const ALL: [Container; 3] = [Container::Mp4, Container::Mov, Container::Mkv];

    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Container::Mp4 => "mp4",
            Container::Mov => "mov",
            Container::Mkv => "mkv",
        }
    }

    #[must_use]
    pub const fn mime_type(self) -> &'static str {
        match self {
            Container::Mp4 => "video/mp4",
            Container::Mov => "video/quicktime",
            Container::Mkv => "video/x-matroska",
        }
    }

    /// Whether the format carries [`crate::Spherical`] metadata.
    #[must_use]
    pub const fn holds_spherical(self) -> bool {
        !matches!(self, Container::Mov)
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        self.extension()
    }

    #[must_use]
    pub fn from_name(name: &str) -> Option<Container> {
        named(&Container::ALL, name, Container::name)
    }
}

/// Whether an export holds a constant quality or a bitrate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum RateMode {
    #[default]
    Quality,
    Bitrate,
}

impl RateMode {
    pub const ALL: [RateMode; 2] = [RateMode::Quality, RateMode::Bitrate];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            RateMode::Quality => "quality",
            RateMode::Bitrate => "bitrate",
        }
    }

    #[must_use]
    pub fn from_name(name: &str) -> Option<RateMode> {
        named(&RateMode::ALL, name, RateMode::name)
    }

    /// The encoder's rate control for this mode, from a quality of 1–100 or megabits a second.
    #[must_use]
    pub fn control(self, quality: u8, megabits: u32) -> RateControl {
        match self {
            RateMode::Quality => RateControl::Quality(quality),
            RateMode::Bitrate => RateControl::Bitrate(u64::from(megabits) * MEGA),
        }
    }
}

/// The file format of a sound-only export: WAV, or AAC in an `.m4a` file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SoundFormat {
    #[default]
    Wav,
    Aac,
}

impl SoundFormat {
    pub const ALL: [SoundFormat; 2] = [SoundFormat::Wav, SoundFormat::Aac];

    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            SoundFormat::Wav => "wav",
            SoundFormat::Aac => "m4a",
        }
    }

    #[must_use]
    pub const fn mime_type(self) -> &'static str {
        match self {
            SoundFormat::Wav => "audio/wav",
            SoundFormat::Aac => "audio/mp4",
        }
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            SoundFormat::Wav => "wav",
            SoundFormat::Aac => "aac",
        }
    }

    #[must_use]
    pub fn from_name(name: &str) -> Option<SoundFormat> {
        named(&SoundFormat::ALL, name, SoundFormat::name)
    }
}

impl VideoCodec {
    /// The codecs offered for exported files.
    pub const EXPORTED: [VideoCodec; 3] = [VideoCodec::H264, VideoCodec::Hevc, VideoCodec::Av1];

    #[must_use]
    pub fn from_name(name: &str) -> Option<VideoCodec> {
        named(
            &[
                VideoCodec::H264,
                VideoCodec::Hevc,
                VideoCodec::Av1,
                VideoCodec::Vp9,
            ],
            name,
            VideoCodec::name,
        )
    }
}

impl EncoderChoice {
    /// The choices offered for exported files.
    pub const EXPORTED: [EncoderChoice; 6] = [
        EncoderChoice::Auto,
        EncoderChoice::Only(EncoderBackend::Nvenc),
        EncoderChoice::Only(EncoderBackend::Amf),
        EncoderChoice::Only(EncoderBackend::Qsv),
        EncoderChoice::Only(EncoderBackend::Vaapi),
        EncoderChoice::Only(EncoderBackend::Software),
    ];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            EncoderChoice::Auto => "auto",
            EncoderChoice::Only(EncoderBackend::Nvenc) => "nvenc",
            EncoderChoice::Only(EncoderBackend::Amf) => "amf",
            EncoderChoice::Only(EncoderBackend::Qsv) => "qsv",
            EncoderChoice::Only(EncoderBackend::Vaapi) => "vaapi",
            EncoderChoice::Only(EncoderBackend::VulkanVideo) => "vulkan",
            EncoderChoice::Only(EncoderBackend::Software) => "software",
        }
    }

    #[must_use]
    pub fn from_name(name: &str) -> Option<EncoderChoice> {
        named(&EncoderChoice::EXPORTED, name, EncoderChoice::name)
    }
}

impl EncodeSpeed {
    pub const ALL: [EncodeSpeed; 4] = [
        EncodeSpeed::Fastest,
        EncodeSpeed::Fast,
        EncodeSpeed::Balanced,
        EncodeSpeed::Slow,
    ];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            EncodeSpeed::Fastest => "fastest",
            EncodeSpeed::Fast => "fast",
            EncodeSpeed::Balanced => "balanced",
            EncodeSpeed::Slow => "slow",
        }
    }

    #[must_use]
    pub fn from_name(name: &str) -> Option<EncodeSpeed> {
        named(&EncodeSpeed::ALL, name, EncodeSpeed::name)
    }
}
