use animator_panorama::Panorama;
use animator_transport::MixLayout;
use rikka_audio_decode::WavDepth;
use rikka_i18n::{Label, tr};
use rikka_video::{
    Container, EncodeSpeed, EncoderBackend, EncoderChoice, RateMode, SoundFormat, VideoCodec,
};

use crate::encoding::Target;
use crate::export::sound_bitrate;

pub fn container_label(container: Container) -> Label {
    Label::from(match container {
        Container::Mp4 => "MP4",
        Container::Mkv => "Matroska (MKV)",
        Container::Mov => "QuickTime (MOV)",
    })
}

pub fn codec_label(codec: VideoCodec) -> Label {
    Label::from(match codec {
        VideoCodec::H264 => "H.264",
        VideoCodec::Hevc => "H.265",
        VideoCodec::Av1 => "AV1",
        VideoCodec::Vp9 => "VP9",
    })
}

pub fn encoder_label(encoder: EncoderChoice) -> Label {
    match encoder {
        EncoderChoice::Auto => tr!("animator.export.encoder_auto"),
        EncoderChoice::Only(backend) => backend_label(backend),
    }
}

pub fn backend_label(backend: EncoderBackend) -> Label {
    match backend {
        EncoderBackend::Nvenc => Label::from("NVENC"),
        EncoderBackend::Amf => Label::from("AMF"),
        EncoderBackend::Qsv => Label::from("Quick Sync"),
        EncoderBackend::Vaapi => Label::from("VA-API"),
        EncoderBackend::VulkanVideo => Label::from("Vulkan Video"),
        EncoderBackend::Software => tr!("animator.export.encoder_software"),
    }
}

pub fn speed_label(speed: EncodeSpeed) -> Label {
    match speed {
        EncodeSpeed::Fastest => tr!("animator.export.speed_fastest"),
        EncodeSpeed::Fast => tr!("animator.export.speed_fast"),
        EncodeSpeed::Balanced => tr!("animator.export.speed_balanced"),
        EncodeSpeed::Slow => tr!("animator.export.speed_slow"),
    }
}

pub fn rate_label(rate: RateMode) -> Label {
    match rate {
        RateMode::Quality => tr!("animator.export.rate_quality"),
        RateMode::Bitrate => tr!("animator.export.rate_bitrate"),
    }
}

pub fn target_label(target: Target) -> Label {
    match target {
        Target::Video => tr!("animator.export.target_video"),
        Target::Audio => tr!("animator.export.target_audio"),
    }
}

pub fn sound_format_label(format: SoundFormat) -> Label {
    Label::from(match format {
        SoundFormat::Wav => "WAV",
        SoundFormat::Aac => "AAC (M4A)",
    })
}

pub fn projection_label(panorama: Option<Panorama>) -> Label {
    match panorama {
        None => tr!("animator.export.projection_flat"),
        Some(Panorama::Mono) => Label::from("360°"),
        Some(Panorama::Stereo) => Label::from("360° 3D"),
        Some(Panorama::Vr180) => Label::from("VR180"),
    }
}

pub fn sound_bitrate_label(layout: MixLayout, stereo_bitrate: u32) -> Label {
    match layout {
        MixLayout::Stereo => Label::from(format!("AAC {stereo_bitrate} kbit/s")),
        MixLayout::Ambisonic => tr!(
            "animator.export.ambisonic_bitrate",
            bitrate = sound_bitrate(layout, stereo_bitrate)
        ),
    }
}

pub fn depth_label(depth: WavDepth) -> Label {
    match depth {
        WavDepth::Pcm16 => tr!("animator.export.depth_16"),
        WavDepth::Pcm24 => tr!("animator.export.depth_24"),
        WavDepth::Float32 => tr!("animator.export.depth_float"),
    }
}
