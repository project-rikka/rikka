use std::path::Path;

use rikka_xdg::{RecentApplication, RecentFile, RecentFiles};

const NOTEPAD: RecentApplication = RecentApplication::new("rikka-notepad", "rikka-notepad %u");
const SHOWN: usize = 10;
const TEXT: &str = "text/plain";

pub(crate) fn load() -> Vec<RecentFile> {
    let Some(recent) = RecentFiles::user() else {
        return Vec::new();
    };
    match recent.for_application(&NOTEPAD, SHOWN) {
        Ok(files) => files,
        Err(error) => {
            tracing::warn!(%error, "failed to read recently used files");
            Vec::new()
        }
    }
}

pub(crate) fn note(path: &Path) -> Vec<RecentFile> {
    let Some(recent) = RecentFiles::user() else {
        return Vec::new();
    };
    if let Err(error) = recent.add(path, TEXT, &NOTEPAD) {
        tracing::warn!(%error, path = %path.display(), "failed to add recently used file");
    }
    load()
}
