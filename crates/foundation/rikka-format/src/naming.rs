use std::path::Path;

const LONGEST_NAME: usize = 255;
const LONGEST_FOREIGN_NAME: usize = 200;
const LONGEST_EXTENSION: usize = 20;

const WINDOWS_FORBIDDEN: &str = "<>:\"|?*";
const WINDOWS_DEVICES: [&str; 6] = ["con", "prn", "aux", "nul", "conin$", "conout$"];
const WINDOWS_PORTS: [&str; 2] = ["com", "lpt"];
const WINDOWS_PORT_NUMBERS: &str = "0123456789¹²³";

/// The last component of `path` for display, or the whole path when it has none.
#[must_use]
pub fn display_file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// `name` with `index` before its extension, shortened where a file system would refuse the length.
#[must_use]
pub fn numbered_name(name: &str, index: usize) -> String {
    numbered_name_within(name, index, LONGEST_NAME)
}

/// `name` with `index` before its extension, in at most `longest` bytes.
#[must_use]
pub fn numbered_name_within(name: &str, index: usize, longest: usize) -> String {
    let number = format!(" ({index})");
    let name = shortened_name(name, longest.saturating_sub(number.len()));
    match split(&name) {
        (stem, Some(extension)) => format!("{stem}{number}.{extension}"),
        (stem, None) => format!("{stem}{number}"),
    }
}

#[must_use]
pub fn name_stem(name: &str) -> &str {
    split(name).0
}

#[must_use]
pub fn unique_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    numbered_names(name)
        .find(|candidate| !taken(candidate))
        .unwrap_or_else(|| name.to_owned())
}

/// `name`, then `name (2)`, `name (3)` and on, numbered before the extension.
pub fn numbered_names(name: &str) -> impl Iterator<Item = String> + '_ {
    std::iter::once(name.to_owned()).chain((2..).map(|index| numbered_name(name, index)))
}

/// The name a file someone else named may be saved under, or `None` when nothing usable is left.
///
/// It is one path component of at most 200 bytes, cut before its extension, without control
/// characters or the direction overrides that disguise an extension. On Windows it is also never a
/// device or a name Windows rewrites.
#[must_use]
pub fn safe_file_name(suggested: &str) -> Option<String> {
    let last = suggested.rsplit(['/', '\\']).next().unwrap_or_default();
    let name: String = last
        .chars()
        .filter(|character| !character.is_control() && !is_direction_control(*character))
        .map(
            |character| match cfg!(windows) && WINDOWS_FORBIDDEN.contains(character) {
                true => '_',
                false => character,
            },
        )
        .collect();
    let name = shortened_name(name.trim(), LONGEST_FOREIGN_NAME);
    let name = match cfg!(windows) {
        true => windows_name(&name),
        false => name,
    };
    (!name.trim_start_matches('.').is_empty()).then_some(name)
}

fn is_direction_control(character: char) -> bool {
    matches!(
        u32::from(character),
        0x061c | 0x200e | 0x200f | 0x202a..=0x202e | 0x2066..=0x2069
    )
}

/// `name` in at most `longest` bytes, cut before its extension.
#[must_use]
pub fn shortened_name(name: &str, longest: usize) -> String {
    if name.len() <= longest {
        return name.to_owned();
    }
    match split(name) {
        (stem, Some(extension)) if extension.len() <= LONGEST_EXTENSION.min(longest / 2) => {
            let room = longest - extension.len() - 1;
            let stem = &stem[..stem.floor_char_boundary(room)];
            format!("{}.{extension}", stem.trim_end())
        }
        _ => name[..name.floor_char_boundary(longest)]
            .trim_end()
            .to_owned(),
    }
}

fn windows_name(name: &str) -> String {
    let name = name.trim_end_matches(['.', ' ']);
    let base = name.split('.').next().unwrap_or_default().trim_end();
    let base = base.to_ascii_lowercase();
    let is_port = WINDOWS_PORTS.iter().any(|port| {
        base.strip_prefix(port).is_some_and(|number| {
            number.chars().count() == 1 && WINDOWS_PORT_NUMBERS.contains(number)
        })
    });
    match is_port || WINDOWS_DEVICES.contains(&base.as_str()) {
        true => format!("_{name}"),
        false => name.to_owned(),
    }
}

fn split(name: &str) -> (&str, Option<&str>) {
    const COMPOUND: &[&str] = &["gz", "bz2", "xz", "zst", "lz", "lzma", "z"];

    let Some(dot) = name.rfind('.').filter(|&dot| dot > 0) else {
        return (name, None);
    };
    let (stem, extension) = (&name[..dot], &name[dot + 1..]);
    if COMPOUND.contains(&extension.to_ascii_lowercase().as_str())
        && let Some(inner) = stem.rfind('.').filter(|&inner| inner > 0)
    {
        return (&name[..inner], Some(&name[inner + 1..]));
    }
    (stem, Some(extension))
}
