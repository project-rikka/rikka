use std::borrow::Cow;
use std::fs;
use std::path::{Path, PathBuf};

const OUTSIDE: &str = "outside";
const PICTURES: &[&str] = &[
    "png", "jpg", "jpeg", "jfif", "bmp", "dib", "tga", "dds", "ppm", "pfm", "hdr", "exr", "gif",
    "webp", "tif", "tiff", "ktx2", "sph", "spa",
];

pub fn file_name(uri: &str) -> &str {
    uri.rsplit(['/', '\\']).next().unwrap_or(uri)
}

pub fn stem(uri: &str) -> &str {
    let name = file_name(uri);
    match name.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => name,
    }
}

pub fn has_extension(uri: &str, extensions: &[&str]) -> bool {
    file_name(uri)
        .rsplit_once('.')
        .is_some_and(|(stem, extension)| !stem.is_empty() && lists_extension(extensions, extension))
}

pub(crate) fn lists_extension(extensions: &[&str], extension: &str) -> bool {
    extensions
        .iter()
        .any(|known| known.eq_ignore_ascii_case(extension))
}

pub(crate) struct Place {
    pub above: usize,
    pub parts: Vec<String>,
}

impl Place {
    pub(crate) fn of(uri: &str) -> Self {
        let mut place = Self {
            above: 0,
            parts: Vec::new(),
        };
        for part in uri.split(['/', '\\']) {
            match part {
                "" | "." => {}
                ".." => {
                    if place.parts.pop().is_none() {
                        place.above += 1;
                    }
                }
                drive if place.parts.is_empty() && is_drive(drive) => {}
                name => place.parts.push(name.to_owned()),
            }
        }
        place
    }

    fn joined(&self, above: &str) -> String {
        std::iter::repeat_n(above, self.above)
            .chain(self.parts.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join("/")
    }
}

pub(crate) fn key(uri: &str) -> String {
    Place::of(uri).joined("..").to_lowercase()
}

pub fn relative_parts(uri: &str) -> Option<Vec<String>> {
    let place = Place::of(uri);
    (place.above == 0).then_some(place.parts)
}

/// The name a resource keeps when it is written beside its model: `uri` itself, or a path in an
/// `outside` folder for one that climbs above the model's own.
pub fn settled(uri: &str) -> Cow<'_, str> {
    let place = Place::of(uri);
    match place.above {
        0 => Cow::Borrowed(uri),
        _ => Cow::Owned(place.joined(OUTSIDE)),
    }
}

pub(crate) fn is_picture(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| lists_extension(PICTURES, extension))
}

fn is_drive(part: &str) -> bool {
    let bytes = part.as_bytes();
    bytes.len() == 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

pub(crate) fn find(directory: &Path, parts: &[String]) -> Option<PathBuf> {
    let Some((name, rest)) = parts.split_first() else {
        return Some(directory.to_path_buf());
    };
    let direct = directory.join(name);
    if direct.exists()
        && let Some(found) = find(&direct, rest)
    {
        return Some(found);
    }
    let wanted = folded(name);
    let mut alike: Vec<PathBuf> = fs::read_dir(directory)
        .ok()?
        .flatten()
        .filter(|entry| folded(&entry.file_name().to_string_lossy()) == wanted)
        .map(|entry| entry.path())
        .filter(|path| *path != direct)
        .collect();
    alike.sort_unstable();
    alike.iter().find_map(|path| find(path, rest))
}

fn folded(name: &str) -> String {
    let trimmed = name.trim_end_matches([' ', '.']);
    match trimmed.is_empty() {
        true => name.to_lowercase(),
        false => trimmed.to_lowercase(),
    }
}

pub(crate) fn contained(root: &Path, path: &Path) -> Option<PathBuf> {
    let root = root.canonicalize().ok()?;
    let path = path.canonicalize().ok()?;
    path.starts_with(&root).then_some(path)
}
