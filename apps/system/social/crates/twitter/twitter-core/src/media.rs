use std::time::Duration;

use crate::picture::{PictureSize, sized_picture};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Media {
    pub key: String,
    pub kind: MediaKind,
    pub picture: String,
    pub width: u32,
    pub height: u32,
    pub alt: Option<String>,
    pub sensitive: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MediaKind {
    Photo,
    Video {
        duration: Option<Duration>,
        variants: Vec<Variant>,
    },
    Gif {
        variants: Vec<Variant>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Variant {
    pub url: String,
    pub content_type: String,
    pub bitrate: Option<u32>,
}

const MP4: &str = "video/mp4";

impl Media {
    #[must_use]
    pub fn picture_url(&self, size: PictureSize) -> String {
        sized_picture(&self.picture, size)
    }

    #[must_use]
    pub fn aspect(&self) -> f32 {
        if self.width == 0 || self.height == 0 {
            16.0 / 9.0
        } else {
            self.width as f32 / self.height as f32
        }
    }

    #[must_use]
    pub fn is_playable(&self) -> bool {
        !matches!(self.kind, MediaKind::Photo)
    }

    #[must_use]
    pub fn variants(&self) -> &[Variant] {
        match &self.kind {
            MediaKind::Photo => &[],
            MediaKind::Video { variants, .. } | MediaKind::Gif { variants } => variants,
        }
    }

    #[must_use]
    pub fn best_mp4(&self) -> Option<&Variant> {
        self.variants()
            .iter()
            .filter(|variant| variant.content_type == MP4)
            .max_by_key(|variant| variant.bitrate.unwrap_or(0))
    }

    #[must_use]
    pub fn download_url(&self) -> String {
        match &self.kind {
            MediaKind::Photo => self.picture_url(PictureSize::Original),
            MediaKind::Video { .. } | MediaKind::Gif { .. } => self
                .best_mp4()
                .map_or_else(|| self.picture.clone(), |variant| variant.url.clone()),
        }
    }
}
