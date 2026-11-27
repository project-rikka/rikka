use std::path::{Path, PathBuf};

use files_vfs::Operation;
use rikka_file_operations::TaskKind;
use rikka_mime::MimeType;
use rikka_types::Choice;
use rikka_video::{EncodeSpeed, EncoderChoice, VideoCodec, VideoTarget};

use crate::batch;
use crate::error::ConvertError;
use crate::kind::Kind;
use crate::landing::Landing;
use crate::movie::{movie_quality, reencode};
use crate::progress::Watch;
use crate::sound::audio_target;
use crate::target::{MOVIE_SIZES, SoundFormat};
use crate::tuning::{Quality, Scale};

const CONTAINER: &str = "mp4";
const WORKERS: usize = 1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Codec {
    #[default]
    H264,
    Hevc,
    Av1,
}

impl Codec {
    pub const ALL: [Codec; 3] = [Codec::H264, Codec::Hevc, Codec::Av1];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Codec::H264 => "H.264",
            Codec::Hevc => "HEVC",
            Codec::Av1 => "AV1",
        }
    }

    const fn video(self) -> VideoCodec {
        match self {
            Codec::H264 => VideoCodec::H264,
            Codec::Hevc => VideoCodec::Hevc,
            Codec::Av1 => VideoCodec::Av1,
        }
    }
}

impl Choice for Codec {
    const ALL: &'static [Codec] = &Codec::ALL;

    fn slug(self) -> &'static str {
        match self {
            Codec::H264 => "h264",
            Codec::Hevc => "hevc",
            Codec::Av1 => "av1",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Compression {
    pub codec: Codec,
    pub quality: Quality,
    pub scale: Scale,
    pub sound: bool,
}

impl Compression {
    pub const SIZES: [Scale; 5] = MOVIE_SIZES;
}

impl Default for Compression {
    fn default() -> Compression {
        Compression {
            codec: Codec::default(),
            quality: Quality::Best,
            scale: Scale::Original,
            sound: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Compress {
    pub sources: Vec<PathBuf>,
    pub compression: Compression,
    pub suffix: String,
    pub not_smaller: String,
}

#[must_use]
pub fn compress(order: Compress) -> Operation {
    rikka_file_operations::spawn(TaskKind::Compress, move |reporter| {
        batch::each(reporter, &order.sources, WORKERS, |source, watch| {
            one(source, &order, watch)
        })
    })
}

#[must_use]
pub fn compressible<'a>(sources: impl IntoIterator<Item = (&'a str, &'a MimeType)>) -> bool {
    let mut any = false;
    for (name, mime) in sources {
        if Kind::detect(name, mime) != Some(Kind::Movie) {
            return false;
        }
        any = true;
    }
    any
}

fn one(source: &Path, order: &Compress, watch: &Watch) -> Result<(), ConvertError> {
    let name = source
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .ok_or_else(|| ConvertError::Other(format!("{} names no file", source.display())))?;
    let folder = source.parent().unwrap_or(Path::new("."));
    let output = format!(
        "{}{}.{CONTAINER}",
        rikka_format::name_stem(&name),
        order.suffix
    );
    let landing = Landing::file(folder, &output);
    encode(source, order.compression, landing.draft(), watch)?;
    if watch.is_cancelled() {
        return Err(ConvertError::Cancelled);
    }
    let original = source.metadata()?.len();
    let compressed = landing.draft().metadata()?.len();
    if compressed >= original {
        return Err(ConvertError::Other(order.not_smaller.clone()));
    }
    landing.settle()?;
    Ok(())
}

fn encode(
    source: &Path,
    compression: Compression,
    draft: &Path,
    watch: &Watch,
) -> Result<(), ConvertError> {
    let quality = compression.quality;
    let video = VideoTarget::new(compression.codec.video())
        .quality(movie_quality(quality))
        .speed(EncodeSpeed::Slow)
        .backend(EncoderChoice::Auto)
        .reencode();
    let audio = match compression.sound {
        true => audio_target(SoundFormat::Aac, quality),
        false => None,
    };
    reencode(source, draft, video, compression.scale, audio, watch)
}
