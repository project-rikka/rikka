use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::error::Error;
use crate::raw::CHUNK;
use crate::status::{Phase, Reporter};
use crate::wim::{check_splittable, split_wim, swm_name};

pub(crate) const FAT32_LARGEST: u64 = u32::MAX as u64;
const PART_LIMIT: u64 = 4000 * 1024 * 1024;
const LOADER_FOLDERS: [&str; 2] = ["efi", "boot"];
const LOADER_PREFIX: &str = "boot";
const LOADER_SUFFIX: &str = ".efi";
const SPLITTABLE: &str = "wim";

#[derive(Debug)]
enum Item {
    Folder(PathBuf),
    File { relative: PathBuf, size: u64 },
    Split { relative: PathBuf, size: u64 },
}

#[derive(Debug)]
pub(crate) struct Plan {
    items: Vec<Item>,
    pub(crate) bytes: u64,
}

pub(crate) struct Copied {
    files: Vec<(PathBuf, [u8; 32])>,
}

pub(crate) fn plan(root: &Path) -> Result<Plan, Error> {
    if !has_loader(root) {
        return Err(Error::NoBootLoader);
    }
    let mut plan = Plan {
        items: Vec::new(),
        bytes: 0,
    };
    walk(root, Path::new(""), &mut plan)?;
    Ok(plan)
}

fn walk(root: &Path, relative: &Path, plan: &mut Plan) -> Result<(), Error> {
    let mut entries: Vec<fs::DirEntry> = fs::read_dir(root.join(relative))
        .map_err(read_error)?
        .collect::<io::Result<_>>()
        .map_err(read_error)?;
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let kind = entry.file_type().map_err(read_error)?;
        let child = relative.join(entry.file_name());
        if kind.is_dir() {
            plan.items.push(Item::Folder(child.clone()));
            walk(root, &child, plan)?;
        } else if kind.is_file() {
            let size = entry.metadata().map_err(read_error)?.len();
            plan.bytes += size;
            plan.items.push(if size <= FAT32_LARGEST {
                Item::File {
                    relative: child,
                    size,
                }
            } else if is_splittable(&child) {
                let mut wim = File::open(root.join(&child)).map_err(read_error)?;
                check_splittable(&mut wim, PART_LIMIT)
                    .map_err(|error| unsplittable(&child, error))?;
                Item::Split {
                    relative: child,
                    size,
                }
            } else {
                return Err(Error::TooLargeForFat32 {
                    name: child.display().to_string(),
                });
            });
        } else {
            tracing::debug!(entry = %child.display(), "skipping a non-regular entry");
        }
    }
    Ok(())
}

pub(crate) fn copy(
    plan: &Plan,
    from: &Path,
    to: &Path,
    reporter: &mut Reporter,
) -> Result<Copied, Error> {
    reporter.phase(Phase::Writing, Some(plan.bytes));
    let mut copied = Copied { files: Vec::new() };
    let mut buffer = vec![0; CHUNK];
    let mut done = 0;
    for item in &plan.items {
        reporter.check()?;
        match item {
            Item::Folder(relative) => {
                fs::create_dir_all(to.join(relative)).map_err(write_error)?;
            }
            Item::File { relative, size } => {
                let digest = copy_file(
                    &from.join(relative),
                    &to.join(relative),
                    &mut buffer,
                    |written| {
                        reporter.check()?;
                        reporter.advance(done + written);
                        Ok(())
                    },
                )?;
                copied.files.push((relative.clone(), digest));
                done += size;
            }
            Item::Split { relative, size } => {
                for (part, digest) in split(from, to, relative, |written| {
                    reporter.check()?;
                    reporter.advance(done + written);
                    Ok(())
                })? {
                    copied.files.push((part, digest));
                }
                done += size;
            }
        }
    }
    Ok(copied)
}

pub(crate) fn verify(copied: &Copied, root: &Path, reporter: &mut Reporter) -> Result<(), Error> {
    let total = copied
        .files
        .iter()
        .filter_map(|(relative, _)| fs::metadata(root.join(relative)).ok())
        .map(|metadata| metadata.len())
        .sum();
    reporter.phase(Phase::Verifying, Some(total));
    let mut done = 0;
    let mut buffer = vec![0; CHUNK];
    for (relative, expected) in &copied.files {
        let mut file = File::open(root.join(relative)).map_err(read_back)?;
        let mut hasher = Sha256::new();
        loop {
            reporter.check()?;
            let read = file.read(&mut buffer).map_err(read_back)?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
            done += read as u64;
            reporter.advance(done);
        }
        if finish(hasher) != *expected {
            return Err(Error::FileMismatch {
                name: relative.display().to_string(),
            });
        }
    }
    Ok(())
}

fn copy_file(
    from: &Path,
    to: &Path,
    buffer: &mut [u8],
    mut copied: impl FnMut(u64) -> Result<(), Error>,
) -> Result<[u8; 32], Error> {
    let mut source = File::open(from).map_err(read_error)?;
    let modified = source.metadata().and_then(|metadata| metadata.modified());
    let mut target = File::create_new(to).map_err(write_error)?;
    let mut hasher = Sha256::new();
    let mut written = 0;
    loop {
        let read = source.read(buffer).map_err(read_error)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        target.write_all(&buffer[..read]).map_err(write_error)?;
        written += read as u64;
        copied(written)?;
    }
    if let Ok(modified) = modified
        && let Err(error) = target.set_modified(modified)
    {
        tracing::debug!(%error, file = %to.display(), "failed to keep the modification time");
    }
    Ok(finish(hasher))
}

fn split(
    from: &Path,
    to: &Path,
    relative: &Path,
    copied: impl FnMut(u64) -> Result<(), Error>,
) -> Result<Vec<(PathBuf, [u8; 32])>, Error> {
    let folder = relative.parent().unwrap_or(Path::new(""));
    let stem = relative
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut source = File::open(from.join(relative)).map_err(read_error)?;
    let mut names = Vec::new();
    let parts = split_wim(
        &mut source,
        PART_LIMIT,
        |part| {
            let part_name = folder.join(swm_name(&stem, part));
            let file = File::create_new(to.join(&part_name))?;
            names.push(part_name);
            Ok(Hashing {
                inner: file,
                hasher: Sha256::new(),
            })
        },
        copied,
    )
    .map_err(|error| unsplittable(relative, error))?;
    Ok(names
        .into_iter()
        .zip(parts)
        .map(|(part, hashing)| (part, finish(hashing.hasher)))
        .collect())
}

fn unsplittable(relative: &Path, error: Error) -> Error {
    match error {
        Error::Wim(reason) => Error::Unsplittable {
            name: relative.display().to_string(),
            reason,
        },
        other => other,
    }
}

fn has_loader(root: &Path) -> bool {
    let mut folder = root.to_owned();
    for wanted in LOADER_FOLDERS {
        let Some(found) = child_named(&folder, wanted) else {
            return false;
        };
        folder = found;
    }
    fs::read_dir(&folder).is_ok_and(|entries| {
        entries.flatten().any(|entry| {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            name.starts_with(LOADER_PREFIX) && name.ends_with(LOADER_SUFFIX)
        })
    })
}

fn child_named(folder: &Path, wanted: &str) -> Option<PathBuf> {
    fs::read_dir(folder)
        .ok()?
        .flatten()
        .find(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .eq_ignore_ascii_case(wanted)
                && entry.file_type().is_ok_and(|kind| kind.is_dir())
        })
        .map(|entry| entry.path())
}

fn is_splittable(relative: &Path) -> bool {
    relative
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(SPLITTABLE))
}

fn finish(hasher: Sha256) -> [u8; 32] {
    let mut digest = [0; 32];
    digest.copy_from_slice(&hasher.finalize());
    digest
}

struct Hashing {
    inner: File,
    hasher: Sha256,
}

impl Write for Hashing {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let written = self.inner.write(bytes)?;
        self.hasher.update(&bytes[..written]);
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

fn read_error(error: io::Error) -> Error {
    Error::Read(error.to_string())
}

fn write_error(error: io::Error) -> Error {
    Error::Write(error.to_string())
}

fn read_back(error: io::Error) -> Error {
    Error::ReadBack(error.to_string())
}
