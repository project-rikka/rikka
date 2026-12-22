use std::ops::RangeInclusive;

use rikka_types::Choice;

use crate::key::Key;
use crate::schema::Schema;
use crate::value::Value;

pub const DOMAIN: &str = "rikka.replay";

pub const ENABLED: &str = "enabled";
pub const SUBJECT: &str = "subject";
pub const APPS: &str = "apps";
pub const LENGTH: &str = "length";
pub const MEMORY: &str = "memory";
pub const FPS: &str = "fps";
pub const QUALITY: &str = "quality";
pub const CODEC: &str = "codec";
pub const SOUND: &str = "sound";
pub const MICROPHONE: &str = "microphone";
pub const MICROPHONE_DEVICE: &str = "microphone-device";
pub const CURSOR: &str = "cursor";
pub const FOLDER: &str = "folder";

pub const ENABLED_DEFAULT: bool = false;
pub const LENGTH_DEFAULT: i64 = 120;
pub const MEMORY_DEFAULT: i64 = 1024;
pub const FPS_DEFAULT: i64 = 60;
pub const QUALITY_DEFAULT: i64 = 70;
pub const SOUND_DEFAULT: bool = true;
pub const MICROPHONE_DEFAULT: bool = false;
pub const CURSOR_DEFAULT: bool = true;

pub const UNSET: &str = "";

pub const LENGTHS: RangeInclusive<i64> = 30..=1200;
pub const LENGTH_STEP: i64 = 30;
pub const MEMORIES: RangeInclusive<i64> = 128..=16384;
pub const MEMORY_STEP: i64 = 128;
pub const FPSES: RangeInclusive<i64> = 10..=240;
pub const QUALITIES: RangeInclusive<i64> = 1..=100;

const SCREEN: &str = "screen";
const CHOSEN_APPS: &str = "apps";
const WINDOWS: &str = "windows";

const AUTO: &str = "auto";
const HEVC: &str = "hevc";
const H264: &str = "h264";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Subject {
    #[default]
    Screen,
    Apps,
    Windows,
}

impl Choice for Subject {
    const ALL: &'static [Subject] = &[Subject::Screen, Subject::Apps, Subject::Windows];

    fn slug(self) -> &'static str {
        match self {
            Subject::Screen => SCREEN,
            Subject::Apps => CHOSEN_APPS,
            Subject::Windows => WINDOWS,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Codec {
    #[default]
    Auto,
    Hevc,
    H264,
}

impl Choice for Codec {
    const ALL: &'static [Codec] = &[Codec::Auto, Codec::Hevc, Codec::H264];

    fn slug(self) -> &'static str {
        match self {
            Codec::Auto => AUTO,
            Codec::Hevc => HEVC,
            Codec::H264 => H264,
        }
    }
}

#[must_use]
pub fn apps(value: &Value) -> Vec<String> {
    value.get().unwrap_or_default()
}

#[must_use]
pub fn schema() -> Schema {
    Schema::new(DOMAIN)
        .summary(
            "Instant replay",
        )
        .key(Key::bool(ENABLED, ENABLED_DEFAULT).summary(
            "Whether to keep the last few minutes in memory; nothing is written to disk until a replay is saved",
        ))
        .key(Key::choice::<Subject>(SUBJECT).summary(
            "What to record: all displays, the windows of selected apps, or every window separately, including hidden ones",
        ))
        .key(Key::list(APPS, []).summary(
            "App IDs to record when the subject is `apps`",
        ))
        .key(
            Key::int(LENGTH, LENGTH_DEFAULT)
                .summary("Seconds to keep")
                .range(LENGTHS),
        )
        .key(
            Key::int(MEMORY, MEMORY_DEFAULT)
                .summary(
                    "Memory limit, in MiB; the oldest footage is dropped first",
                )
                .range(MEMORIES),
        )
        .key(
            Key::int(FPS, FPS_DEFAULT)
                .summary("Maximum frames per second")
                .range(FPSES),
        )
        .key(
            Key::int(QUALITY, QUALITY_DEFAULT)
                .summary("Replay quality, held constant")
                .range(QUALITIES),
        )
        .key(Key::choice::<Codec>(CODEC).summary(
            "Video codec; automatic uses H.265 if the GPU can encode it, otherwise H.264",
        ))
        .key(Key::bool(SOUND, SOUND_DEFAULT).summary("Whether to record desktop audio"))
        .key(Key::bool(MICROPHONE, MICROPHONE_DEFAULT).summary(
            "Whether to record the microphone on a separate track",
        ))
        .key(
            Key::string(MICROPHONE_DEVICE, UNSET)
                .summary("Microphone to record; empty for the default"),
        )
        .key(Key::bool(CURSOR, CURSOR_DEFAULT).summary("Whether replays include the pointer"))
        .key(Key::string(FOLDER, UNSET).summary(
            "Folder for saved replays; empty for Replays in the Videos folder",
        ))
}
