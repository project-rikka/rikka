use std::time::Duration;

use serde::Deserialize;

use super::nullable;

const MEDIUM: &str = "600x600";
const LARGE: &str = "1920x1080";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UgoiraQuality {
    Medium,
    Large,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct UgoiraFrame {
    pub file: String,
    pub delay: Duration,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Ugoira {
    pub zip: String,
    pub frames: Vec<UgoiraFrame>,
}

impl Ugoira {
    #[must_use]
    pub fn zip_url(&self, quality: UgoiraQuality) -> String {
        match quality {
            UgoiraQuality::Medium => self.zip.clone(),
            UgoiraQuality::Large => self.zip.replace(MEDIUM, LARGE),
        }
    }

    #[must_use]
    pub fn duration(&self) -> Duration {
        self.frames.iter().map(|frame| frame.delay).sum()
    }
}

#[derive(Debug, Default, Deserialize)]
struct WireZip {
    #[serde(default, deserialize_with = "nullable")]
    medium: String,
}

#[derive(Debug, Default, Deserialize)]
struct WireFrame {
    #[serde(default, deserialize_with = "nullable")]
    file: String,
    #[serde(default, deserialize_with = "nullable")]
    delay: u64,
}

#[derive(Debug, Deserialize)]
pub(crate) struct WireUgoira {
    #[serde(default, deserialize_with = "nullable")]
    zip_urls: WireZip,
    #[serde(default, deserialize_with = "nullable")]
    frames: Vec<WireFrame>,
}

impl From<WireUgoira> for Ugoira {
    fn from(wire: WireUgoira) -> Ugoira {
        Ugoira {
            zip: wire.zip_urls.medium,
            frames: wire
                .frames
                .into_iter()
                .filter(|frame| !frame.file.is_empty())
                .map(|frame| UgoiraFrame {
                    file: frame.file,
                    delay: Duration::from_millis(frame.delay.max(1)),
                })
                .collect(),
        }
    }
}
