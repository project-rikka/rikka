use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};
use std::time::SystemTime;

use rikka_image::Image;
use rikka_sync::Mutex;
use rikka_theme_wallpaper::ThemeWallpaper;
use rikka_ui::VideoController;
use shell_kit::Placement;
use shell_kit::pictures::{self, Developed, Within};

use crate::Choice;
use crate::kind::Kind;
use crate::luminance::{FirstFrame, Luminance};
use crate::media::{Media, Picture, Still, Video};
use crate::thumbnails::Thumbnails;

const UNKNOWN_COVER: (u32, u32) = (1920, 1080);

static DECODED: Mutex<Vec<(Stamp, CachedMedia)>> = Mutex::new(Vec::new());

#[derive(Clone, Debug, PartialEq, Eq)]
struct Stamp {
    path: PathBuf,
    modified: Option<SystemTime>,
    len: u64,
    covered: Option<(u32, u32)>,
}

#[derive(Debug)]
enum CachedMedia {
    Still(Weak<Still>),
    Video(Weak<Video>),
}

impl CachedMedia {
    fn media(&self) -> Option<Media> {
        match self {
            CachedMedia::Still(still) => still.upgrade().map(Media::still),
            CachedMedia::Video(video) => video.upgrade().map(Media::video),
        }
    }
}

pub fn load(choice: &Choice, covered: Option<(u32, u32)>) -> Result<Media, String> {
    match choice {
        Choice::Theme => Ok(themed(covered)),
        Choice::File(path) => load_file(path, covered),
    }
}

#[must_use]
pub fn shared(choice: &Choice, covered: Option<(u32, u32)>) -> Option<Media> {
    match choice {
        Choice::Theme => Some(themed(covered)),
        Choice::File(path) => shared_file(path, covered),
    }
}

pub(crate) fn glimpse(choice: &Choice) -> Option<Media> {
    let picture = choice
        .file()
        .filter(|path| Kind::from_path(path) == Some(Kind::Still))?;
    let thumbnail = Thumbnails::shared()?.made_for(picture)?;
    match pictures::develop(&thumbnail, None, Within::Cover) {
        Ok(image) => Some(Media::still(Arc::new(still_of(image)))),
        Err(error) => {
            tracing::warn!(
                "failed to read the thumbnail of {}: {error}",
                picture.display()
            );
            None
        }
    }
}

fn themed(covered: Option<(u32, u32)>) -> Media {
    let (width, height) = covered.unwrap_or(UNKNOWN_COVER);
    Media::theme(ThemeWallpaper::new(width, height))
}

fn load_file(path: &Path, covered: Option<(u32, u32)>) -> Result<Media, String> {
    let Some(stamp) = stamp(path, covered) else {
        return Err(format!("{} is not a file", path.display()));
    };

    if let Some(shared) = take_shared(&mut DECODED.lock(), &stamp) {
        return Ok(shared);
    }
    let (media, cached) =
        if rikka_media_format::kind(path) == Some(rikka_media_format::Kind::Picture) {
            let still = Arc::new(still_of(pictures::develop(path, covered, Within::Cover)?));
            let cached = CachedMedia::Still(Arc::downgrade(&still));
            (Media::still(still), cached)
        } else {
            let video = Arc::new(Video {
                controller: video(path),
                first_frame: FirstFrame {
                    path: stamp.path.clone(),
                    modified: stamp.modified,
                },
            });
            let cached = CachedMedia::Video(Arc::downgrade(&video));
            (Media::video(video), cached)
        };
    let mut decoded = DECODED.lock();
    if let Some(shared) = take_shared(&mut decoded, &stamp) {
        return Ok(shared);
    }
    decoded.push((stamp, cached));
    Ok(media)
}

fn still_of(image: Image) -> Still {
    let (width, height) = image.dimensions();
    let pixels = image.into_rgba8();
    let luminance = Luminance::from_rgba8(width, height, &pixels);
    Still {
        picture: Picture::from(Developed::from_rgba8(width, height, pixels).source()),
        luminance,
    }
}

fn shared_file(path: &Path, covered: Option<(u32, u32)>) -> Option<Media> {
    let stamp = stamp(path, covered)?;
    take_shared(&mut DECODED.lock(), &stamp)
}

fn video(path: &Path) -> VideoController {
    let controller = VideoController::open(path);
    controller.set_looping(true);
    controller.play();
    controller
}

pub fn cover_of(screen: &Placement) -> Option<(u32, u32)> {
    let side = |logical: f32| (logical * screen.scale).round() as u32;
    let (width, height) = (side(screen.size.width), side(screen.size.height));
    (width > 0 && height > 0).then_some((width, height))
}

fn stamp(path: &Path, covered: Option<(u32, u32)>) -> Option<Stamp> {
    let metadata = std::fs::metadata(path).ok()?;
    metadata.is_file().then(|| Stamp {
        path: path.to_path_buf(),
        modified: metadata.modified().ok(),
        len: metadata.len(),
        covered,
    })
}

fn take_shared(decoded: &mut Vec<(Stamp, CachedMedia)>, stamp: &Stamp) -> Option<Media> {
    let mut hit = None;
    decoded.retain(|(known, cached)| match cached.media() {
        Some(media) => {
            if known == stamp {
                hit = Some(media);
            }
            true
        }
        None => false,
    });
    hit
}
