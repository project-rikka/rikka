use std::path::{Path, PathBuf};

use crate::timing::Timing;

pub const VIDEOS: &[&str] = &[
    "mp4", "m4v", "mov", "mkv", "webm", "avi", "wmv", "mpg", "mpeg", "ts", "ogv",
];

pub const IMAGES: &[&str] = &[
    "png", "jpg", "jpeg", "webp", "bmp", "gif", "tga", "tif", "tiff", "avif", "heic", "heif", "jxl",
];

pub const SOURCE_OPTIONS: &[&str] = &["off", "camera", "video", "image", "mirror"];

pub const FIT_OPTIONS: &[&str] = &["fill", "fit", "stretch"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SourceKind {
    #[default]
    Off,
    Camera,
    Video,
    Image,
    Mirror,
}

impl SourceKind {
    pub const ALL: [Self; 5] = [
        Self::Off,
        Self::Camera,
        Self::Video,
        Self::Image,
        Self::Mirror,
    ];

    #[must_use]
    pub fn from_option(option: f32) -> Self {
        option_at(&Self::ALL, option)
    }

    #[must_use]
    pub fn option(self) -> usize {
        self as usize
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        SOURCE_OPTIONS[self.option()]
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Fit {
    #[default]
    Fill,
    Fit,
    Stretch,
}

impl Fit {
    pub const ALL: [Self; 3] = [Self::Fill, Self::Fit, Self::Stretch];

    #[must_use]
    pub fn from_option(option: f32) -> Self {
        option_at(&Self::ALL, option)
    }

    #[must_use]
    pub fn option(self) -> usize {
        self as usize
    }
}

fn option_at<T: Copy + Default>(all: &[T], option: f32) -> T {
    let index = option.round();
    match index >= 0.0 && (index as usize) < all.len() {
        true => all[index as usize],
        false => T::default(),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Footage {
    pub path: PathBuf,
    pub timing: Timing,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Source {
    #[default]
    Off,
    Camera(String),
    Video(Footage),
    Image(PathBuf),
    Mirror,
}

impl Source {
    #[must_use]
    pub fn kind(&self) -> SourceKind {
        match self {
            Self::Off => SourceKind::Off,
            Self::Camera(_) => SourceKind::Camera,
            Self::Video(_) => SourceKind::Video,
            Self::Image(_) => SourceKind::Image,
            Self::Mirror => SourceKind::Mirror,
        }
    }

    #[must_use]
    pub fn file(&self) -> Option<&Path> {
        match self {
            Self::Video(footage) => Some(&footage.path),
            Self::Image(path) => Some(path),
            Self::Off | Self::Camera(_) | Self::Mirror => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Display {
    pub source: Source,
    pub fit: Fit,
}
