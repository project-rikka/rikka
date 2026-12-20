use animator_cast::{LARGEST_SIDE, Resolution, SMALLEST_SIDE};
use animator_export::{
    BITRATES, EYE_DISTANCES, Encoding, FRAME_RATES, PROJECTIONS, Projection, QUALITIES,
    SOUND_BITRATES, TARGETS, WAV_DEPTHS, name_of, named,
};
use rikka_settings::{Key, Schema};
use rikka_video::{Container, EncodeSpeed, EncoderChoice, RateMode, SoundFormat, VideoCodec};

use super::Preferences;

const WIDTH: &str = "output-width";
const HEIGHT: &str = "output-height";
const FRAME_RATE: &str = "export-frame-rate";
const CONTAINER: &str = "export-container";
const CODEC: &str = "export-codec";
const ENCODER: &str = "export-encoder";
const SPEED: &str = "export-speed";
const RATE: &str = "export-rate";
const QUALITY: &str = "export-quality";
const BITRATE: &str = "export-bitrate";
const SOUND: &str = "export-sound";
const SOUND_BITRATE: &str = "export-sound-bitrate";
const TARGET: &str = "export-target";
const AUDIO_CODEC: &str = "export-audio-codec";
const WAV_DEPTH: &str = "export-wav-depth";
const PROJECTION: &str = "export-projection";
const PANORAMA_WIDTH: &str = "export-panorama-width";
const EYE_DISTANCE: &str = "export-eye-distance";

impl Preferences {
    pub fn resolution(&self) -> Resolution {
        let settings = self.0.borrow();
        Resolution::new(settings.get(WIDTH), settings.get(HEIGHT)).unwrap_or_default()
    }

    pub fn keep_resolution(&self, resolution: Resolution) {
        let mut settings = self.0.borrow_mut();
        settings.set(WIDTH, resolution.width());
        settings.set(HEIGHT, resolution.height());
    }

    pub fn encoding(&self) -> Encoding {
        let settings = self.0.borrow();
        let fallback = Encoding::default();
        let choice = |key: &str| settings.get::<String>(key);
        Encoding {
            frame_rate: named(&FRAME_RATES, &choice(FRAME_RATE)).unwrap_or(fallback.frame_rate),
            container: Container::from_name(&choice(CONTAINER)).unwrap_or(fallback.container),
            codec: VideoCodec::from_name(&choice(CODEC))
                .filter(|codec| VideoCodec::EXPORTED.contains(codec))
                .unwrap_or(fallback.codec),
            encoder: EncoderChoice::from_name(&choice(ENCODER)).unwrap_or(fallback.encoder),
            speed: EncodeSpeed::from_name(&choice(SPEED)).unwrap_or(fallback.speed),
            rate: RateMode::from_name(&choice(RATE)).unwrap_or(fallback.rate),
            quality: u8::try_from(settings.get::<u32>(QUALITY))
                .ok()
                .filter(|quality| QUALITIES.contains(quality))
                .unwrap_or(fallback.quality),
            bitrate: Some(settings.get::<u32>(BITRATE))
                .filter(|bitrate| BITRATES.contains(bitrate))
                .unwrap_or(fallback.bitrate),
            sound: settings.get(SOUND),
            sound_bitrate: Some(settings.get::<u32>(SOUND_BITRATE))
                .filter(|bitrate| SOUND_BITRATES.contains(bitrate))
                .unwrap_or(fallback.sound_bitrate),
            target: named(&TARGETS, &choice(TARGET)).unwrap_or(fallback.target),
            sound_format: SoundFormat::from_name(&choice(AUDIO_CODEC))
                .unwrap_or(fallback.sound_format),
            wav_depth: named(&WAV_DEPTHS, &choice(WAV_DEPTH)).unwrap_or(fallback.wav_depth),
        }
    }

    pub fn keep_encoding(&self, encoding: &Encoding) {
        let mut settings = self.0.borrow_mut();
        settings.set(FRAME_RATE, name_of(&FRAME_RATES, encoding.frame_rate));
        settings.set(CONTAINER, encoding.container.name());
        settings.set(CODEC, encoding.codec.name());
        settings.set(ENCODER, encoding.encoder.name());
        settings.set(SPEED, encoding.speed.name());
        settings.set(RATE, encoding.rate.name());
        settings.set(QUALITY, encoding.quality);
        settings.set(BITRATE, encoding.bitrate);
        settings.set(SOUND, encoding.sound);
        settings.set(SOUND_BITRATE, encoding.sound_bitrate);
        settings.set(TARGET, name_of(&TARGETS, encoding.target));
        settings.set(AUDIO_CODEC, encoding.sound_format.name());
        settings.set(WAV_DEPTH, name_of(&WAV_DEPTHS, encoding.wav_depth));
    }

    pub fn projection(&self) -> Projection {
        let settings = self.0.borrow();
        let fallback = Projection::default();
        let panorama =
            named(&PROJECTIONS, &settings.get::<String>(PROJECTION)).unwrap_or(fallback.panorama);
        let width = settings.get::<u32>(PANORAMA_WIDTH);
        let projection = Projection {
            eye_distance_mm: u8::try_from(settings.get::<u32>(EYE_DISTANCE))
                .ok()
                .filter(|distance| EYE_DISTANCES.contains(distance))
                .unwrap_or(fallback.eye_distance_mm),
            width,
            ..fallback
        };
        projection.choose(panorama)
    }

    pub fn keep_projection(&self, projection: &Projection) {
        let mut settings = self.0.borrow_mut();
        settings.set(PROJECTION, name_of(&PROJECTIONS, projection.panorama));
        settings.set(PANORAMA_WIDTH, projection.width);
        settings.set(EYE_DISTANCE, projection.eye_distance_mm);
    }
}

pub(super) fn keys(schema: Schema) -> Schema {
    let projection = Projection::default();
    let default = Resolution::default();
    let encoding = Encoding::default();
    schema
        .key(side(WIDTH, default.width()).summary("Output width in pixels"))
        .key(side(HEIGHT, default.height()).summary("Output height in pixels"))
        .key(
            choice(
                FRAME_RATE,
                &FRAME_RATES,
                name_of(&FRAME_RATES, encoding.frame_rate),
            )
            .summary("Frames per second of exported videos"),
        )
        .key(
            named_choice(
                CONTAINER,
                Container::ALL.map(Container::name),
                encoding.container.name(),
            )
            .summary("File format of exported videos"),
        )
        .key(
            named_choice(
                CODEC,
                VideoCodec::EXPORTED.map(VideoCodec::name),
                encoding.codec.name(),
            )
            .summary("Video codec of exported videos"),
        )
        .key(
            named_choice(
                ENCODER,
                EncoderChoice::EXPORTED.map(EncoderChoice::name),
                encoding.encoder.name(),
            )
            .summary("Encoder used to export videos"),
        )
        .key(
            named_choice(
                SPEED,
                EncodeSpeed::ALL.map(EncodeSpeed::name),
                encoding.speed.name(),
            )
            .summary("Encoding speed of exported videos"),
        )
        .key(
            named_choice(
                RATE,
                RateMode::ALL.map(RateMode::name),
                encoding.rate.name(),
            )
            .summary("Whether exports hold a quality or a bitrate"),
        )
        .key(
            Key::int(QUALITY, i64::from(encoding.quality))
                .range(i64::from(*QUALITIES.start())..=i64::from(*QUALITIES.end()))
                .summary("Constant quality of exported videos, 1 to 100"),
        )
        .key(
            Key::int(BITRATE, i64::from(encoding.bitrate))
                .range(i64::from(*BITRATES.start())..=i64::from(*BITRATES.end()))
                .summary("Video bitrate of exported videos in Mbit/s"),
        )
        .key(
            Key::bool(SOUND, encoding.sound).summary("Whether exported videos carry the sound mix"),
        )
        .key(
            Key::int(SOUND_BITRATE, i64::from(encoding.sound_bitrate))
                .choices(SOUND_BITRATES.map(i64::from))
                .summary("AAC bitrate of exported videos and sound in kbit/s"),
        )
        .key(
            choice(TARGET, &TARGETS, name_of(&TARGETS, encoding.target))
                .summary("Whether exports write a video or only the sound mix"),
        )
        .key(
            named_choice(
                AUDIO_CODEC,
                SoundFormat::ALL.map(SoundFormat::name),
                encoding.sound_format.name(),
            )
            .summary("File format of sound-only exports"),
        )
        .key(
            choice(
                WAV_DEPTH,
                &WAV_DEPTHS,
                name_of(&WAV_DEPTHS, encoding.wav_depth),
            )
            .summary("Sample format of WAV sound exports"),
        )
        .key(
            choice(
                PROJECTION,
                &PROJECTIONS,
                name_of(&PROJECTIONS, projection.panorama),
            )
            .summary("Whether exported videos are standard or 360°, 360° 3D or VR180"),
        )
        .key(
            Key::int(PANORAMA_WIDTH, i64::from(projection.width))
                .range(i64::from(SMALLEST_SIDE)..=i64::from(LARGEST_SIDE))
                .summary("Width in pixels of exported VR videos"),
        )
        .key(
            Key::int(EYE_DISTANCE, i64::from(projection.eye_distance_mm))
                .range(i64::from(*EYE_DISTANCES.start())..=i64::from(*EYE_DISTANCES.end()))
                .summary("Distance between the eyes of stereoscopic VR videos in millimetres"),
        )
}

fn side(name: &str, default: u32) -> Key {
    Key::int(name, i64::from(default)).range(i64::from(SMALLEST_SIDE)..=i64::from(LARGEST_SIDE))
}

fn choice<T>(name: &str, table: &[(T, &str)], default: &str) -> Key {
    named_choice(name, table.iter().map(|(_, value)| *value), default)
}

fn named_choice<'a>(name: &str, names: impl IntoIterator<Item = &'a str>, default: &str) -> Key {
    Key::string(name, default).choices(names.into_iter().map(str::to_owned))
}
