use std::collections::HashSet;
use std::path::{Path, PathBuf};

use files_core::{Entry, Location};
use rikka_file_operations::EntryKind;
use rikka_mime::{Database, MimeType};
use rikka_parallel::Parallel;

use crate::backend::{Detail, ListOptions};
use crate::error::{Error, Result};

const STATS: Parallel = Parallel::new("rikka-files-stat").grain(256);

pub(crate) struct Reading<'a> {
    pub(crate) mime: &'a Database,
    pub(crate) scheme: &'a str,
    pub(crate) detail: Detail,
}

pub(crate) fn list(
    mime: &Database,
    scheme: &str,
    directory: &Path,
    at: &Location,
    options: ListOptions,
) -> Result<Vec<Entry>> {
    let listed = std::fs::read_dir(directory).map_err(|error| Error::from_io(&error, at))?;
    let hidden = match options.detail {
        Detail::Typed => hidden_list(directory),
        Detail::Bare => HashSet::new(),
    };
    let reading = Reading {
        mime,
        scheme,
        detail: options.detail,
    };
    let named: Vec<Named> = listed
        .flatten()
        .filter_map(|dir_entry| {
            let name = dir_entry.file_name().to_string_lossy().into_owned();
            let hidden = is_hidden(&name, &hidden);
            (options.show_hidden || !hidden).then(|| Named {
                path: dir_entry.path(),
                name,
                hidden,
            })
        })
        .collect();
    Ok(STATS
        .map(named, |named| {
            entry(&reading, &named.path, named.name, named.hidden).ok()
        })
        .into_iter()
        .flatten()
        .collect())
}

struct Named {
    path: PathBuf,
    name: String,
    hidden: bool,
}

pub(crate) fn entry(
    reading: &Reading<'_>,
    path: &Path,
    name: String,
    hidden: bool,
) -> Result<Entry> {
    let local = rikka_file_operations::Entry::read(path)
        .map_err(|error| error.map(|_| Location::from_scheme_and_path(reading.scheme, path)))?;
    Ok(adopted(reading, local, name, hidden))
}

pub(crate) fn adopted(
    reading: &Reading<'_>,
    local: rikka_file_operations::Entry,
    name: String,
    hidden: bool,
) -> Entry {
    let Reading {
        mime,
        scheme,
        detail,
    } = *reading;
    let broken = local.link.as_ref().is_some_and(|link| link.broken);
    Entry {
        name,
        kind: local.kind,
        mime: type_of(mime, detail, local.kind, &local.path, broken),
        size: local.size,
        modified: local.modified,
        created: local.created,
        mode: local.mode,
        hidden,
        link: local.link,
        location: Location::from_scheme_and_path(scheme, &local.path),
    }
}

fn type_of(
    mime: &Database,
    detail: Detail,
    kind: EntryKind,
    path: &Path,
    broken: bool,
) -> MimeType {
    if kind.is_directory() {
        return MimeType::well_known(MimeType::DIRECTORY);
    }
    if broken {
        return MimeType::well_known(MimeType::SYMLINK);
    }
    if kind != EntryKind::File || detail == Detail::Bare {
        return MimeType::well_known(MimeType::UNKNOWN);
    }
    mime.for_file(path)
}

fn is_hidden(name: &str, listed: &HashSet<String>) -> bool {
    name.starts_with('.') || listed.contains(name)
}

fn hidden_list(directory: &Path) -> HashSet<String> {
    std::fs::read_to_string(directory.join(".hidden"))
        .map(|text| {
            text.lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default()
}
