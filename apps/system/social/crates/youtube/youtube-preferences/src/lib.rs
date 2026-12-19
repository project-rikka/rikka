use std::collections::BTreeSet;
use std::path::PathBuf;

use rikka_settings::{Key, Schema, Value};
use rikka_types::Choice;
use youtube_sponsorblock::Category;

const DOMAIN: &str = "rikka.youtube";
const QUALITY: &str = "quality";
const AUTOPLAY: &str = "autoplay";
const CAPTIONS: &str = "captions";
const CAPTION_LANGUAGE: &str = "caption-language";
const VOLUME: &str = "volume";
const HISTORY: &str = "history";
const SPONSORBLOCK: &str = "sponsorblock";
const SKIPPED: &str = "sponsorblock-skip";
const DOWNLOADS: &str = "downloads";
const THEATER: &str = "theater";
const DEFAULT_SKIPPED: [Category; 3] = [
    Category::Sponsor,
    Category::SelfPromotion,
    Category::Interaction,
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Quality {
    Highest,
    P2160,
    P1440,
    #[default]
    P1080,
    P720,
    P480,
    P360,
    P240,
}

impl Quality {
    #[must_use]
    pub fn ceiling(self) -> Option<u32> {
        match self {
            Quality::Highest => None,
            Quality::P2160 => Some(2160),
            Quality::P1440 => Some(1440),
            Quality::P1080 => Some(1080),
            Quality::P720 => Some(720),
            Quality::P480 => Some(480),
            Quality::P360 => Some(360),
            Quality::P240 => Some(240),
        }
    }
}

impl Choice for Quality {
    const ALL: &'static [Quality] = &[
        Quality::Highest,
        Quality::P2160,
        Quality::P1440,
        Quality::P1080,
        Quality::P720,
        Quality::P480,
        Quality::P360,
        Quality::P240,
    ];

    fn slug(self) -> &'static str {
        match self {
            Quality::Highest => "highest",
            Quality::P2160 => "2160p",
            Quality::P1440 => "1440p",
            Quality::P1080 => "1080p",
            Quality::P720 => "720p",
            Quality::P480 => "480p",
            Quality::P360 => "360p",
            Quality::P240 => "240p",
        }
    }
}

#[derive(Debug)]
pub struct Preferences(rikka_settings::seam::Preferences);

impl Preferences {
    #[must_use]
    pub fn open() -> Preferences {
        Preferences(rikka_settings::seam::Preferences::open(Self::schema()))
    }

    #[must_use]
    pub fn schema() -> Schema {
        Schema::new(DOMAIN)
            .summary("YouTube")
            .key(Key::choice::<Quality>(QUALITY).summary("Highest video quality played"))
            .key(Key::bool(AUTOPLAY, true).summary("Play the next video when one ends"))
            .key(Key::bool(CAPTIONS, false).summary("Show captions when a video has them"))
            .key(
                Key::string(CAPTION_LANGUAGE, "")
                    .summary("Caption language code; empty follows the interface language"),
            )
            .key(
                Key::float(VOLUME, 1.0)
                    .range(0.0..=1.0)
                    .summary("Player volume"),
            )
            .key(Key::bool(HISTORY, true).summary("Remember watched videos and searches"))
            .key(
                Key::bool(SPONSORBLOCK, true)
                    .summary("Mark community-submitted segments with SponsorBlock"),
            )
            .key(
                Key::list(
                    SKIPPED,
                    DEFAULT_SKIPPED.map(|category| Value::String(category.slug().to_owned())),
                )
                .summary("SponsorBlock categories skipped automatically"),
            )
            .key(
                Key::string(DOWNLOADS, "")
                    .summary("Folder downloads are saved to; empty uses the Videos folder"),
            )
            .key(Key::bool(THEATER, false).summary("Show the player across the whole window width"))
    }

    #[must_use]
    pub fn quality(&self) -> Quality {
        self.0.choice(QUALITY)
    }

    pub fn set_quality(&mut self, quality: Quality) {
        self.0.set_choice(QUALITY, quality);
    }

    #[must_use]
    pub fn autoplay(&self) -> bool {
        self.0.get(AUTOPLAY)
    }

    pub fn set_autoplay(&mut self, on: bool) {
        self.0.set(AUTOPLAY, on);
    }

    #[must_use]
    pub fn captions(&self) -> bool {
        self.0.get(CAPTIONS)
    }

    pub fn set_captions(&mut self, on: bool) {
        self.0.set(CAPTIONS, on);
    }

    #[must_use]
    pub fn caption_language(&self) -> Option<String> {
        Some(self.0.get::<String>(CAPTION_LANGUAGE)).filter(|language| !language.is_empty())
    }

    pub fn set_caption_language(&mut self, language: &str) {
        self.0.set(CAPTION_LANGUAGE, language);
    }

    #[must_use]
    pub fn volume(&self) -> f32 {
        (self.0.get::<f64>(VOLUME) as f32).clamp(0.0, 1.0)
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.0.set(VOLUME, f64::from(volume.clamp(0.0, 1.0)));
    }

    #[must_use]
    pub fn history(&self) -> bool {
        self.0.get(HISTORY)
    }

    pub fn set_history(&mut self, on: bool) {
        self.0.set(HISTORY, on);
    }

    #[must_use]
    pub fn sponsorblock(&self) -> bool {
        self.0.get(SPONSORBLOCK)
    }

    pub fn set_sponsorblock(&mut self, on: bool) {
        self.0.set(SPONSORBLOCK, on);
    }

    #[must_use]
    pub fn skipped(&self) -> BTreeSet<Category> {
        self.0
            .get::<Vec<String>>(SKIPPED)
            .iter()
            .filter_map(|slug| Category::from_slug(slug))
            .collect()
    }

    pub fn set_skipped(&mut self, category: Category, skipped: bool) {
        let mut set = self.skipped();
        match skipped {
            true => set.insert(category),
            false => set.remove(&category),
        };
        let slugs: Vec<String> = set
            .into_iter()
            .map(|category| category.slug().to_owned())
            .collect();
        self.0.set(SKIPPED, slugs);
    }

    #[must_use]
    pub fn downloads(&self) -> Option<PathBuf> {
        Some(self.0.get::<String>(DOWNLOADS))
            .filter(|folder| !folder.is_empty())
            .map(PathBuf::from)
    }

    pub fn set_downloads(&mut self, folder: &std::path::Path) {
        self.0.set(DOWNLOADS, folder.to_string_lossy().into_owned());
    }

    #[must_use]
    pub fn theater(&self) -> bool {
        self.0.get(THEATER)
    }

    pub fn set_theater(&mut self, on: bool) {
        self.0.set(THEATER, on);
    }
}
