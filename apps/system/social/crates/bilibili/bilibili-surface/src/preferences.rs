use std::path::{Path, PathBuf};
use std::time::Duration;

use bilibili_api::Codec;
use rikka_dirs::{UserDir, UserDirs};
use rikka_file_format::JsonFormat;
use serde::{Deserialize, Serialize};

const FORMAT: JsonFormat = JsonFormat::new("rikka-bilibili-preferences");
const FILE: &str = "bilibili/preferences.json";
const SAVES: &str = "bilibili";
pub(crate) const SPEEDS: [u64; 5] = [12, 10, 8, 6, 4];
pub(crate) const AREAS: [f32; 4] = [0.25, 0.5, 0.75, 1.0];
pub(crate) const SCALES: [f32; 4] = [0.8, 1.0, 1.2, 1.5];
pub(crate) const OPACITIES: [f32; 4] = [0.4, 0.6, 0.8, 1.0];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum CodecChoice {
    Compatible,
    Efficient,
    Newest,
}

impl CodecChoice {
    pub(crate) const ALL: [CodecChoice; 3] = [
        CodecChoice::Compatible,
        CodecChoice::Efficient,
        CodecChoice::Newest,
    ];

    pub(crate) fn order(self) -> [Codec; 3] {
        match self {
            CodecChoice::Compatible => [Codec::Avc, Codec::Hevc, Codec::Av1],
            CodecChoice::Efficient => [Codec::Hevc, Codec::Avc, Codec::Av1],
            CodecChoice::Newest => [Codec::Av1, Codec::Hevc, Codec::Avc],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct DanmakuChoices {
    pub(crate) shown: bool,
    pub(crate) speed: usize,
    pub(crate) area: usize,
    pub(crate) scale: usize,
    pub(crate) opacity: usize,
    pub(crate) overlap: bool,
    pub(crate) scroll: bool,
    pub(crate) top: bool,
    pub(crate) bottom: bool,
    pub(crate) colored: bool,
    pub(crate) least_weight: u8,
    pub(crate) words: Vec<String>,
}

impl Default for DanmakuChoices {
    fn default() -> DanmakuChoices {
        DanmakuChoices {
            shown: true,
            speed: 2,
            area: 1,
            scale: 1,
            opacity: 3,
            overlap: false,
            scroll: true,
            top: true,
            bottom: true,
            colored: true,
            least_weight: 0,
            words: Vec::new(),
        }
    }
}

impl DanmakuChoices {
    pub(crate) fn settings(&self) -> bilibili_danmaku::Settings {
        bilibili_danmaku::Settings {
            crossing: Duration::from_secs(SPEEDS[self.speed.min(SPEEDS.len() - 1)]),
            fixed: Duration::from_secs(4),
            area: AREAS[self.area.min(AREAS.len() - 1)],
            scale: SCALES[self.scale.min(SCALES.len() - 1)],
            overlap: self.overlap,
            scroll: self.scroll,
            top: self.top,
            bottom: self.bottom,
            colored: self.colored,
            least_weight: self.least_weight,
            words: self.words.clone(),
        }
    }

    pub(crate) fn opacity(&self) -> f32 {
        OPACITIES[self.opacity.min(OPACITIES.len() - 1)]
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Choices {
    pub(crate) volume: f32,
    pub(crate) ceiling: Option<u32>,
    pub(crate) codec: CodecChoice,
    pub(crate) autoplay: bool,
    pub(crate) subtitles: bool,
    pub(crate) history: bool,
    pub(crate) danmaku: DanmakuChoices,
    pub(crate) folder: Option<PathBuf>,
}

impl Default for Choices {
    fn default() -> Choices {
        Choices {
            volume: 1.0,
            ceiling: None,
            codec: CodecChoice::Compatible,
            autoplay: true,
            subtitles: false,
            history: true,
            danmaku: DanmakuChoices::default(),
            folder: None,
        }
    }
}

#[derive(Debug)]
pub(crate) struct Preferences {
    file: PathBuf,
    pub(crate) choices: Choices,
}

impl Preferences {
    pub(crate) fn open(state: &Path) -> Preferences {
        let file = state.join(FILE);
        let choices = match FORMAT.load(&file) {
            Ok(choices) => choices,
            Err(rikka_file_format::Error::Read { source, .. })
                if source.kind() == std::io::ErrorKind::NotFound =>
            {
                Choices::default()
            }
            Err(error) => {
                tracing::warn!("failed to read the bilibili preferences: {error}");
                Choices::default()
            }
        };
        Preferences { file, choices }
    }

    pub(crate) fn save(&self) {
        if let Some(folder) = self.file.parent()
            && let Err(error) = std::fs::create_dir_all(folder)
        {
            tracing::warn!("failed to make the bilibili folder: {error}");
            return;
        }
        if let Err(error) = FORMAT.save(&self.file, &self.choices) {
            tracing::warn!("failed to save the bilibili preferences: {error}");
        }
    }

    pub(crate) fn folder(&self) -> PathBuf {
        self.choices.folder.clone().unwrap_or_else(|| {
            let dirs = UserDirs::load();
            dirs.path(UserDir::Videos)
                .unwrap_or_else(|| dirs.downloads())
                .join(SAVES)
        })
    }
}
