use rikka_gpu::{VideoChroma, VideoDepth, VideoFormat};
use rikka_remote_wire::{Chroma, Codec as WireCodec, Decoder, Depth, PictureFormat};
use rikka_session::remote::Codec as StatusCodec;
use rikka_vulkan_video::Codec;

use crate::media::{Encodable, Formats, Size};

pub(crate) struct Choice {
    pub(crate) codec: Codec,
    pub(crate) formats: Formats,
    pub(crate) largest: Size,
}

pub(crate) fn choose(decoders: &[Decoder], encodable: &[Encodable]) -> Option<Choice> {
    decoders.iter().find_map(|decoder| {
        let codec = from_wire(decoder.codec)?;
        let shared: Vec<VideoFormat> = encodable
            .iter()
            .find(|encodable| encodable.codec == codec)?
            .formats
            .iter()
            .copied()
            .filter(|format| decoder.formats.contains(format_to_wire(*format)))
            .collect();
        let finest = |chroma| {
            shared
                .iter()
                .copied()
                .find(|format| format.chroma == chroma)
        };
        let full = finest(VideoChroma::Yuv444).or(finest(VideoChroma::Yuv420))?;
        let reduced = finest(VideoChroma::Yuv420).unwrap_or(full);
        Some(Choice {
            codec,
            formats: Formats { full, reduced },
            largest: Size {
                width: u32::from(decoder.max_width),
                height: u32::from(decoder.max_height),
            },
        })
    })
}

fn from_wire(codec: WireCodec) -> Option<Codec> {
    match codec {
        WireCodec::H264 => Some(Codec::H264),
        WireCodec::H265 => Some(Codec::H265),
        WireCodec::Av1 => None,
    }
}

pub(crate) fn to_wire(codec: Codec) -> WireCodec {
    match codec {
        Codec::H264 => WireCodec::H264,
        Codec::H265 => WireCodec::H265,
    }
}

pub(crate) fn format_to_wire(format: VideoFormat) -> PictureFormat {
    PictureFormat {
        chroma: match format.chroma {
            VideoChroma::Yuv420 => Chroma::Yuv420,
            VideoChroma::Yuv444 => Chroma::Yuv444,
        },
        depth: match format.depth {
            VideoDepth::Eight => Depth::Eight,
            VideoDepth::Ten => Depth::Ten,
        },
    }
}

pub(crate) fn to_status(codec: Codec) -> StatusCodec {
    match codec {
        Codec::H264 => StatusCodec::H264,
        Codec::H265 => StatusCodec::H265,
    }
}
