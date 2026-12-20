mod queue;

pub use queue::{Entry, Queue, Status, report_steps};

use std::path::{Path, PathBuf};
use std::time::Duration;

use rikka_types::{CancelToken, Locator};

const EXTENSION: &str = "mp4";
const PARTIAL: &str = "part";
const LONGEST_TITLE: usize = 150;
const FORBIDDEN: &[char] = &['/', '\\', ':', '*', '?', '"', '<', '>', '|', '\0'];

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Video(rikka_video::Error),

    #[error("failed to save the video: {0}")]
    Io(#[from] std::io::Error),

    #[error("the download was cancelled")]
    Cancelled,
}

impl From<rikka_video::Error> for Error {
    fn from(error: rikka_video::Error) -> Error {
        match error {
            rikka_video::Error::Cancelled => Error::Cancelled,
            other => Error::Video(other),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Merge {
    pub picture: Locator,
    pub sound: Locator,
    pub length: Option<Duration>,
}

pub fn save(
    merge: &Merge,
    folder: &Path,
    stem: &str,
    cancel: &CancelToken,
    mut progress: impl FnMut(f32),
) -> Result<PathBuf, Error> {
    std::fs::create_dir_all(folder)?;
    let partial = folder.join(format!("{stem}.{PARTIAL}.{EXTENSION}"));
    let merged = rikka_video::merge(&merge.picture, &merge.sound, &partial, cancel, |reached| {
        if let Some(length) = merge.length.filter(|length| !length.is_zero()) {
            progress((reached.as_secs_f32() / length.as_secs_f32()).clamp(0.0, 1.0));
        }
    });
    if let Err(error) = merged {
        if let Err(removal) = std::fs::remove_file(&partial)
            && removal.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!("failed to remove {}: {removal}", partial.display());
        }
        return Err(error.into());
    }
    let destination = settle(&partial, folder, stem)?;
    progress(1.0);
    Ok(destination)
}

fn settle(partial: &Path, folder: &Path, stem: &str) -> std::io::Result<PathBuf> {
    loop {
        let name = rikka_format::unique_name(&format!("{stem}.{EXTENSION}"), |candidate| {
            folder.join(candidate).exists()
        });
        let destination = folder.join(name);
        match rikka_fs::rename_new(partial, &destination) {
            Ok(()) => return Ok(destination),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
}

#[must_use]
pub fn file_stem(title: &str, id: &str) -> String {
    let title: String = title
        .chars()
        .map(
            |character| match FORBIDDEN.contains(&character) || character.is_control() {
                true => '_',
                false => character,
            },
        )
        .collect();
    let title: String = title
        .trim()
        .trim_matches('.')
        .chars()
        .take(LONGEST_TITLE)
        .collect();
    match title.is_empty() {
        true => id.to_owned(),
        false => format!("{title} [{id}]"),
    }
}
