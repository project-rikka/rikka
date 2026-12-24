use std::io::{self, Write};
use std::path::{Path, PathBuf};

use rikka_fs::Retention;
use rikka_net::Url;

const KEPT: Retention = Retention {
    files: 400,
    bytes: 512 * 1024 * 1024,
};
const LONGEST_NAME: usize = 48;
const TRIES: usize = 64;

#[derive(Debug)]
pub(super) struct Shelf {
    folder: PathBuf,
}

impl Shelf {
    pub(super) fn new(folder: &Path) -> Shelf {
        Shelf {
            folder: folder.to_owned(),
        }
    }

    pub(super) fn put(&self, address: &Url, extension: &str, bytes: &[u8]) -> io::Result<PathBuf> {
        let stamp = jiff::ZonedDateTime::now().strftime("%Y%m%d-%H%M%S");
        let stem = format!("{stamp}-{}", name(address));
        let (path, mut file) = rikka_fs::create_unused((0..TRIES).map(|nth| {
            self.folder.join(match nth {
                0 => format!("{stem}.{extension}"),
                nth => format!("{stem}-{nth}.{extension}"),
            })
        }))?;
        file.write_all(bytes)?;
        Ok(path)
    }

    pub(super) fn prune(&self) {
        let is_page = |path: &Path| {
            path.file_name()
                .is_some_and(|name| !name.as_encoded_bytes().starts_with(b"."))
        };
        if let Err(error) = KEPT.enforce(&self.folder, is_page, |_| false) {
            tracing::debug!(%error, "failed to remove old pages");
        }
    }
}

fn name(address: &Url) -> String {
    let host = address.host_str().unwrap_or_default();
    let last = address
        .path_segments()
        .and_then(|segments| segments.rev().find(|segment| !segment.is_empty()))
        .map(|last| last.rsplit_once('.').map_or(last, |(stem, _)| stem))
        .unwrap_or_default();
    let mut name = String::new();
    for character in host
        .trim_start_matches("www.")
        .chars()
        .chain(['-'])
        .chain(last.chars())
    {
        match character {
            'a'..='z' | '0'..='9' | '.' | '_' => name.push(character),
            'A'..='Z' => name.push(character.to_ascii_lowercase()),
            _ if name.ends_with('-') => {}
            _ => name.push('-'),
        }
    }
    name.truncate(LONGEST_NAME);
    name.trim_matches(['-', '.']).to_owned()
}
