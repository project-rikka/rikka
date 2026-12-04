use std::io::Cursor;
use std::path::{Path, PathBuf};

use rikka_archive::{Archive, ArchiveWriter, CreateOptions, Error, ExtractOptions, Format};

const ALPHABET: [char; 4] = ['a', '.', '/', '\\'];
const ABOVE: [&str; 4] = ["w", "x", "y", "out"];
const LINK_FOLDERS: [&str; 3] = ["", "d/", "d/e/"];

fn every_string(lengths: std::ops::RangeInclusive<u32>) -> impl Iterator<Item = String> {
    lengths.flat_map(|length| {
        (0..ALPHABET.len().pow(length)).map(move |mut index| {
            (0..length)
                .map(|_| {
                    let letter = ALPHABET[index % ALPHABET.len()];
                    index /= ALPHABET.len();
                    letter
                })
                .collect()
        })
    })
}

fn components(text: &str) -> Vec<&str> {
    text.split(['/', '\\'])
        .filter(|part| !part.is_empty() && *part != ".")
        .collect()
}

struct Nest {
    _root: tempfile::TempDir,
    levels: Vec<PathBuf>,
}

impl Nest {
    fn new() -> Nest {
        let root = tempfile::tempdir().unwrap();
        let mut levels = vec![root.path().to_owned()];
        for name in ABOVE {
            levels.push(levels.last().unwrap().join(name));
        }
        Nest {
            _root: root,
            levels,
        }
    }

    fn out(&self) -> &Path {
        self.levels.last().unwrap()
    }

    fn assert_nothing_escaped(&self, case: &str) {
        for (level, below) in self.levels.iter().zip(ABOVE) {
            let names: Vec<_> = std::fs::read_dir(level)
                .map(|listing| listing.map(|item| item.unwrap().file_name()).collect())
                .unwrap_or_default();
            assert!(
                names.iter().all(|name| name == below),
                "{case:?} wrote {names:?} into {}",
                level.display()
            );
        }
    }

    fn clear(&self) {
        match std::fs::remove_dir_all(self.out()) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => panic!("failed to clear the destination: {error}"),
        }
    }
}

pub(crate) fn entry_names_stay_inside(longest: u32) {
    let names: Vec<String> = every_string(0..=longest).collect();
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for name in &names {
        zip.start_file(name.as_str(), zip::write::SimpleFileOptions::default())
            .unwrap();
    }
    let mut archive = Archive::from_bytes(zip.finish().unwrap().into_inner()).unwrap();
    assert_eq!(archive.len(), names.len());
    let nest = Nest::new();
    for (index, name) in names.iter().enumerate() {
        let parts = components(name);
        let safe = !parts.is_empty() && !parts.contains(&"..");
        let result = archive.extract_entries(nest.out(), &[index], ExtractOptions::new());
        match (safe, result) {
            (true, Ok(_)) => {
                assert!(
                    nest.out().join(parts.join("/")).symlink_metadata().is_ok(),
                    "{name:?} was not written where it names"
                );
                nest.assert_nothing_escaped(name);
                nest.clear();
            }
            (false, Err(Error::UnsafeEntryPath(_))) => nest.assert_nothing_escaped(name),
            (_, result) => panic!("{name:?} (safe: {safe}) extracted as {result:?}"),
        }
    }
}

fn resolves_inside(depth: usize, target: &str) -> bool {
    if target.starts_with('/') {
        return false;
    }
    let mut depth = depth as isize;
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => depth -= 1,
            _ => depth += 1,
        }
        if depth < 0 {
            return false;
        }
    }
    true
}

pub(crate) fn link_targets_stay_inside(longest: u32) {
    let directory = tempfile::tempdir().unwrap();
    let targets: Vec<String> = every_string(1..=longest).collect();
    for (depth, folder) in LINK_FOLDERS.into_iter().enumerate() {
        let path = directory.path().join(format!("links{depth}.tar"));
        let mut writer =
            ArchiveWriter::create_as(&path, Format::Tar, CreateOptions::new()).unwrap();
        for (index, target) in targets.iter().enumerate() {
            writer
                .add_symlink(&format!("{folder}l{index}"), target)
                .unwrap();
        }
        writer.finish().unwrap();
        let mut archive = Archive::open(&path).unwrap();
        let nest = Nest::new();
        for (index, target) in targets.iter().enumerate() {
            let link = nest.out().join(format!("{folder}l{index}"));
            let plain = !target.starts_with(['/', '\\']) && !components(target).contains(&"..");
            match archive.extract_entries(nest.out(), &[index], ExtractOptions::new()) {
                Ok(_) => {
                    assert!(
                        resolves_inside(depth, target),
                        "{target:?} at depth {depth} was accepted"
                    );
                    assert!(link.symlink_metadata().is_ok(), "{target:?} made no link");
                }
                Err(Error::UnsafeEntryPath(_)) => {
                    assert!(!plain, "plain {target:?} at depth {depth} was refused");
                    assert!(link.symlink_metadata().is_err());
                }
                Err(error) => panic!("{target:?} at depth {depth}: {error}"),
            }
            nest.assert_nothing_escaped(target);
        }
    }
}
