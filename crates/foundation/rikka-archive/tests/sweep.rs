use std::cell::RefCell;
use std::io::{Cursor, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::thread;

use rikka_archive::{Archive, ArchiveWriter, CreateOptions, Error, Format};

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

fn across_threads(cases: Vec<String>, check: impl Fn(&Nest, usize, &str) + Sync) {
    let threads = thread::available_parallelism().map_or(1, |count| count.get());
    let share = cases.len().div_ceil(threads).max(1);
    thread::scope(|scope| {
        for (chunk, part) in cases.chunks(share).enumerate() {
            let check = &check;
            scope.spawn(move || {
                let nest = Nest::new();
                for (offset, case) in part.iter().enumerate() {
                    check(&nest, chunk * share + offset, case);
                }
            });
        }
    });
}

#[derive(Clone, Default)]
struct Memory(Rc<RefCell<Cursor<Vec<u8>>>>);

impl Memory {
    fn take(&self) -> Cursor<Vec<u8>> {
        Cursor::new(self.0.take().into_inner())
    }
}

impl Write for Memory {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.borrow_mut().write(bytes)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Seek for Memory {
    fn seek(&mut self, position: SeekFrom) -> std::io::Result<u64> {
        self.0.borrow_mut().seek(position)
    }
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
    across_threads(every_string(0..=longest).collect(), |nest, _, name| {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        let packed = Cursor::new(zip.finish().unwrap().into_inner());
        let mut archive = Archive::from_reader(packed).unwrap();
        assert_eq!(archive.len(), 1);
        let parts = components(name);
        let safe = !parts.is_empty() && !parts.contains(&"..");
        match (safe, archive.extract(nest.out())) {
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
    });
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
    for (depth, folder) in LINK_FOLDERS.into_iter().enumerate() {
        across_threads(
            every_string(1..=longest).collect(),
            |nest, index, target| {
                let memory = Memory::default();
                let mut writer =
                    ArchiveWriter::new(memory.clone(), Format::Tar, CreateOptions::new()).unwrap();
                writer
                    .add_symlink(&format!("{folder}l{index}"), target)
                    .unwrap();
                writer.finish().unwrap();
                let mut archive = Archive::from_reader(memory.take()).unwrap();
                let link = nest.out().join(format!("{folder}l{index}"));
                let plain = !target.starts_with(['/', '\\']) && !components(target).contains(&"..");
                match archive.extract(nest.out()) {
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
            },
        );
    }
}
