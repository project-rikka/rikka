use std::path::{Path, PathBuf};

use rikka_dirs::{UserDir, UserDirs};
use rikka_file_format::JsonFormat;
use serde::{Deserialize, Serialize};

const FORMAT: JsonFormat = JsonFormat::new("rikka-pixiv-preferences");
const FILE: &str = "pixiv/preferences.json";
const SAVES: &str = "pixiv";
pub(crate) const TEXT_SIZES: [f32; 5] = [14.0, 16.0, 18.0, 20.0, 24.0];
const TEXT_SIZE: usize = 2;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Choices {
    pub(crate) reveal_adult: bool,
    pub(crate) text_size: usize,
    pub(crate) folder: Option<PathBuf>,
}

impl Default for Choices {
    fn default() -> Choices {
        Choices {
            reveal_adult: false,
            text_size: TEXT_SIZE,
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
                tracing::warn!("failed to read the pixiv preferences: {error}");
                Choices::default()
            }
        };
        Preferences { file, choices }
    }

    pub(crate) fn save(&self) {
        if let Some(folder) = self.file.parent()
            && let Err(error) = std::fs::create_dir_all(folder)
        {
            tracing::warn!("failed to make the pixiv folder: {error}");
            return;
        }
        if let Err(error) = FORMAT.save(&self.file, &self.choices) {
            tracing::warn!("failed to save the pixiv preferences: {error}");
        }
    }

    pub(crate) fn text_size(&self) -> f32 {
        TEXT_SIZES[self.choices.text_size.min(TEXT_SIZES.len() - 1)]
    }

    pub(crate) fn folder(&self) -> PathBuf {
        self.choices.folder.clone().unwrap_or_else(|| {
            let dirs = UserDirs::load();
            dirs.path(UserDir::Pictures)
                .unwrap_or_else(|| dirs.downloads())
                .join(SAVES)
        })
    }
}
