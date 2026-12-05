use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Cursor, ErrorKind};
use std::path::{Path, PathBuf};

use rikka_archive::Archive;
use rikka_net::CancelToken;

use crate::dependency::{Extract, Source};
use crate::error::{self, Error, Result, io};
use crate::pattern::matches_entry;

const STAGING_SUFFIX: &str = ".rikka-new";

struct Selected {
    archive: usize,
    entry: usize,
    name: String,
    size: u64,
}

pub(crate) fn extract(
    extract: &Extract,
    file: &Path,
    destination: &Path,
    cancel: &CancelToken,
    mut progress: impl FnMut(u64, u64),
) -> Result<Vec<PathBuf>> {
    let mut archives = open_sources(&extract.from, file)?;
    let mut selected = Vec::new();
    for member in extract.members {
        let before = selected.len();
        for (archive_index, archive) in archives.iter().enumerate() {
            for (entry_index, entry) in archive.entries().iter().enumerate() {
                if entry.is_file() && matches_entry(member.pattern, entry.name()) {
                    selected.push(Selected {
                        archive: archive_index,
                        entry: entry_index,
                        name: member
                            .rename
                            .map_or_else(|| entry.file_name().to_lowercase(), str::to_owned),
                        size: entry.size(),
                    });
                }
            }
        }
        if selected.len() == before {
            return Err(Error::MissingMember {
                file: extract.from.file(),
                pattern: member.pattern,
            });
        }
    }
    fs::create_dir_all(destination).map_err(io("create", destination))?;
    let mut existing = existing_names(destination)?;
    let total = selected.iter().map(|chosen| chosen.size).sum();
    let mut done = 0;
    progress(done, total);
    let mut placed = Vec::new();
    for chosen in selected {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let archive = &mut archives[chosen.archive];
        let target = place(destination, &chosen.name, &mut existing, |output| {
            archive
                .copy_entry(chosen.entry, output)
                .map(drop)
                .map_err(error::archive(file))
        })?;
        done += chosen.size;
        progress(done, total);
        placed.push(target);
    }
    Ok(placed)
}

fn open_sources(source: &Source, file: &Path) -> Result<Vec<Archive>> {
    let outer = open(file)?;
    let Source::Nested {
        file: name,
        archives: patterns,
    } = *source
    else {
        return Ok(outer);
    };
    let mut nested = Vec::new();
    let mut found = vec![false; patterns.len()];
    for mut archive in outer {
        let mut indices = Vec::new();
        for (index, entry) in archive.entries().iter().enumerate() {
            let mut wanted = false;
            for (pattern, found) in patterns.iter().zip(&mut found) {
                if entry.is_file() && matches_entry(pattern, entry.name()) {
                    *found = true;
                    wanted = true;
                }
            }
            if wanted {
                indices.push(index);
            }
        }
        for index in indices {
            let bytes = archive.read_entry(index).map_err(error::archive(file))?;
            nested.push(Archive::from_reader(Cursor::new(bytes)).map_err(error::archive(file))?);
        }
    }
    if let Some((pattern, _)) = patterns.iter().zip(&found).find(|(_, found)| !**found) {
        return Err(Error::MissingMember {
            file: name,
            pattern,
        });
    }
    Ok(nested)
}

fn open(file: &Path) -> Result<Vec<Archive>> {
    match Archive::open(file) {
        Ok(archive) => Ok(vec![archive]),
        Err(rikka_archive::Error::UnknownFormat) => {
            Archive::open_cabinets(file).map_err(error::archive(file))
        }
        Err(source) => Err(error::archive(file)(source)),
    }
}

fn existing_names(folder: &Path) -> Result<HashMap<String, Vec<String>>> {
    let mut names: HashMap<String, Vec<String>> = HashMap::new();
    for entry in fs::read_dir(folder).map_err(io("read", folder))? {
        let entry = entry.map_err(io("read", folder))?;
        if let Some(name) = entry.file_name().to_str() {
            names
                .entry(name.to_lowercase())
                .or_default()
                .push(name.to_owned());
        }
    }
    Ok(names)
}

pub(crate) fn place(
    folder: &Path,
    name: &str,
    existing: &mut HashMap<String, Vec<String>>,
    write: impl FnOnce(&mut File) -> Result<()>,
) -> Result<PathBuf> {
    let target = folder.join(name);
    let staging = folder.join(format!(".{name}{STAGING_SUFFIX}"));
    remove_if_present(&staging)?;
    let mut output = File::create_new(&staging).map_err(io("create", &staging))?;
    if let Err(error) = write(&mut output) {
        drop(output);
        remove_if_present(&staging)?;
        return Err(error);
    }
    drop(output);
    for variant in existing.remove(&name.to_lowercase()).unwrap_or_default() {
        if variant != name {
            remove_if_present(&folder.join(variant))?;
        }
    }
    fs::rename(&staging, &target).map_err(io("replace", &target))?;
    existing.insert(name.to_lowercase(), vec![name.to_owned()]);
    Ok(target)
}

pub(crate) fn remove_if_present(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(io("remove", path)(error)),
        _ => Ok(()),
    }
}
