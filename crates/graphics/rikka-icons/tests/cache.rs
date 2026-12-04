use std::collections::BTreeSet;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use rikka_icons::{FALLBACK_THEME, Icons};
use tempfile::TempDir;

const FIXTURE: &str = "crates/graphics/rikka-icons/tests/data/cached";
const CACHE: &str = "icon-theme.cache";
const UNCACHED: &str = "48x48/apps/uncached.png";
const SIZES: [u32; 4] = [16, 24, 48, 256];
const SCALES: [u32; 2] = [1, 2];
const LATER: Duration = Duration::from_secs(3600);

fn listed() -> Vec<String> {
    std::fs::read_to_string(Path::new(FIXTURE).join("files.txt"))
        .expect("read the fixture listing")
        .lines()
        .map(str::to_owned)
        .collect()
}

fn theme_tree(cached: bool) -> TempDir {
    let root = tempfile::tempdir().expect("create temp dir");
    let theme = root.path().join(FALLBACK_THEME);
    for file in listed().iter().map(String::as_str).chain([UNCACHED]) {
        let path = theme.join(file);
        std::fs::create_dir_all(path.parent().expect("icon has a folder")).expect("create folder");
        std::fs::write(path, []).expect("write icon");
    }
    std::fs::copy(
        Path::new(FIXTURE).join("index.theme"),
        theme.join("index.theme"),
    )
    .expect("copy index.theme");
    if cached {
        std::fs::copy(Path::new(FIXTURE).join(CACHE), theme.join(CACHE)).expect("copy cache");
        stamp(&theme.join(CACHE), SystemTime::now() + LATER);
    }
    root
}

fn stamp(path: &Path, modified: SystemTime) {
    File::open(path)
        .and_then(|file| file.set_modified(modified))
        .expect("set modification time");
}

fn names() -> BTreeSet<String> {
    listed()
        .iter()
        .filter_map(|file| {
            let name = Path::new(file).file_name()?.to_str()?;
            Some(
                name.rsplit_once('.')
                    .map_or(name, |(stem, _)| stem)
                    .to_owned(),
            )
        })
        .chain(["missing".to_owned()])
        .collect()
}

fn resolved(icons: &Icons, root: &Path) -> Vec<(String, u32, u32, Option<PathBuf>)> {
    let mut resolved = Vec::new();
    for name in names() {
        for size in SIZES {
            for scale in SCALES {
                let icon = icons.lookup(&name, size, scale).map(|icon| {
                    icon.strip_prefix(root)
                        .expect("icon inside the theme")
                        .to_path_buf()
                });
                resolved.push((name.clone(), size, scale, icon));
            }
        }
    }
    resolved
}

#[test]
fn cache_resolves_like_a_scan() {
    let cached = theme_tree(true);
    let scanned = theme_tree(false);

    assert_eq!(
        resolved(&Icons::with_root(cached.path()), cached.path()),
        resolved(&Icons::with_root(scanned.path()), scanned.path()),
    );
}

#[test]
fn valid_cache_is_trusted_and_stale_one_is_scanned() {
    let root = theme_tree(true);
    let icons = Icons::with_root(root.path());
    assert!(
        icons.lookup("uncached", 48, 1).is_none(),
        "a cache newer than its folders answers alone"
    );

    stamp(
        &root.path().join(FALLBACK_THEME).join(CACHE),
        SystemTime::UNIX_EPOCH + Duration::from_secs(1),
    );
    assert!(
        icons.lookup("uncached", 48, 1).is_none(),
        "lookups are cached"
    );
    assert!(
        icons.refreshed().lookup("uncached", 48, 1).is_some(),
        "a cache older than a folder is scanned past"
    );
    assert!(
        Icons::with_root(root.path())
            .lookup("uncached", 48, 1)
            .is_some()
    );
}

#[test]
fn refresh_reads_changed_folders() {
    let root = theme_tree(false);
    let icons = Icons::with_root(root.path());
    assert!(icons.lookup("late", 48, 1).is_none());

    let folder = root.path().join(FALLBACK_THEME).join("48x48/apps");
    std::fs::write(folder.join("late.png"), []).expect("write icon");
    stamp(&folder, SystemTime::now() + LATER);
    let refreshed = icons.refreshed();

    assert!(refreshed.lookup("late", 48, 1).is_some());
    assert_eq!(
        resolved(&refreshed, root.path()),
        resolved(&Icons::with_root(root.path()), root.path()),
    );
}
