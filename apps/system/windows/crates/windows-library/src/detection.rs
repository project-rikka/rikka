use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use windows_pe::Pe;
use windows_prefix::{Prefix, PrefixId};
use windows_settings::LaunchSettings;
use windows_shortcut::Shortcut as ShortcutFile;

use crate::app::{App, Origin, Target};
use crate::command_line;
use crate::environment::shortcut_environment;
use crate::icons::{IconSource, MAX_IMAGE_BYTES};
use crate::rules::{self, Rejection};
use crate::snapshot::{Place, Shortcut, Stamp};

const MAX_SHORTCUT_BYTES: u64 = 1024 * 1024;

const SYSTEM_DRIVE: &str = "c:";

const ARGUMENT_SEPARATOR: char = '\u{1f}';

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub name: String,
    pub target: Target,
    pub arguments: Vec<String>,
    pub working_directory: Option<String>,
    pub icon_source: Option<IconSource>,
    pub shortcut: String,
}

impl Candidate {
    pub fn from_shortcut(prefix: &Prefix, path: &Path) -> Result<Candidate, Rejection> {
        let label = prefix
            .to_windows_path(path)
            .unwrap_or_else(|| path.display().to_string());
        let shortcut = Shortcut {
            place: Place::UserDesktop,
            folder: path
                .parent()
                .and_then(Path::file_name)
                .map(|name| name.to_string_lossy().into_owned()),
            stamp: Stamp::default(),
        };
        examine(prefix, &shortcut_environment(), path, &shortcut, &label)
    }

    #[must_use]
    pub fn into_app(self, prefix: PrefixId, settings: LaunchSettings) -> App {
        App {
            arguments: self.arguments,
            working_directory: self.working_directory,
            settings,
            origin: Origin::Detected {
                shortcut: self.shortcut,
            },
            ..App::new(self.name, prefix, self.target)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    pub shortcut: String,
    pub rejection: Rejection,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Detection {
    pub candidates: Vec<Candidate>,
    pub skipped: Vec<Skipped>,
}

pub(crate) fn detect(prefix: &Prefix, shortcuts: &BTreeMap<PathBuf, Shortcut>) -> Detection {
    let environment = shortcut_environment();
    let mut ordered: Vec<(&PathBuf, &Shortcut)> = shortcuts.iter().collect();
    ordered.sort_by_key(|(path, shortcut)| (shortcut.place, *path));
    let mut detection = Detection::default();
    let mut seen = HashSet::new();
    for (path, shortcut) in ordered {
        let label = prefix
            .to_windows_path(path)
            .unwrap_or_else(|| path.display().to_string());
        let examined =
            examine(prefix, &environment, path, shortcut, &label).and_then(|candidate| match seen
                .insert(duplicate_key(&candidate))
            {
                true => Ok(candidate),
                false => Err(Rejection::Duplicate),
            });
        match examined {
            Ok(candidate) => detection.candidates.push(candidate),
            Err(rejection) => detection.skipped.push(Skipped {
                shortcut: label,
                rejection,
            }),
        }
    }
    detection
}

fn examine(
    prefix: &Prefix,
    environment: &std::collections::HashMap<String, String>,
    path: &Path,
    shortcut: &Shortcut,
    label: &str,
) -> Result<Candidate, Rejection> {
    let file = read_shortcut(path, environment)?;
    let target_text = file
        .target
        .as_deref()
        .map(normalize)
        .filter(|target| !target.is_empty() && !target.contains('%'))
        .ok_or(Rejection::Unresolved)?;
    let file_name = target_text.rsplit('\\').next().unwrap_or(&target_text);
    if let Some(rejection) = rules::by_extension(file_name) {
        return Err(rejection);
    }
    let executable = prefix
        .to_unix_path(&target_text)
        .ok_or(Rejection::Unresolved)?;
    let target = match prefix.to_windows_path(&executable) {
        Some(windows_path) if windows_path.to_lowercase().starts_with(SYSTEM_DRIVE) => {
            if rules::is_system(&windows_path) {
                return Err(Rejection::System);
            }
            Target::Prefix { windows_path }
        }
        _ => Target::Host {
            path: executable.clone(),
        },
    };
    let arguments = file
        .arguments
        .as_deref()
        .map(command_line::split_command_line)
        .unwrap_or_default();
    let shortcut_stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let executable_stem = file_name
        .get(..file_name.len() - ".exe".len())
        .unwrap_or(file_name);
    if let Some(rejection) =
        rules::by_name(&shortcut_stem, executable_stem).or_else(|| rules::by_arguments(&arguments))
    {
        return Err(rejection);
    }
    if !executable.is_file() {
        return Err(Rejection::Missing);
    }
    let working_directory = file
        .working_directory
        .as_deref()
        .map(normalize)
        .filter(|directory| !directory.is_empty() && !directory.contains('%'));
    Ok(Candidate {
        name: suggest_name(
            &shortcut_stem,
            shortcut.folder.as_deref(),
            &executable,
            executable_stem,
        ),
        target,
        arguments,
        working_directory,
        icon_source: icon_source(prefix, &file, &executable),
        shortcut: label.to_owned(),
    })
}

fn read_shortcut(
    path: &Path,
    environment: &std::collections::HashMap<String, String>,
) -> Result<ShortcutFile, Rejection> {
    let unreadable = |reason: &dyn std::fmt::Display| {
        tracing::warn!(path = %path.display(), %reason, "failed to read shortcut");
        Rejection::Unreadable
    };
    let length = fs::metadata(path)
        .map_err(|error| unreadable(&error))?
        .len();
    if length > MAX_SHORTCUT_BYTES {
        return Err(unreadable(&"file is too large"));
    }
    let bytes = fs::read(path).map_err(|error| unreadable(&error))?;
    ShortcutFile::parse(&bytes, environment).map_err(|error| unreadable(&error))
}

fn normalize(windows_path: &str) -> String {
    windows_path.trim().replace('/', "\\")
}

fn duplicate_key(candidate: &Candidate) -> String {
    let location = match &candidate.target {
        Target::Prefix { windows_path } => windows_path.to_lowercase(),
        Target::Host { path } => path.display().to_string(),
    };
    let arguments = candidate.arguments.join(&ARGUMENT_SEPARATOR.to_string());
    format!("{location}{ARGUMENT_SEPARATOR}{arguments}")
}

fn icon_source(prefix: &Prefix, file: &ShortcutFile, executable: &Path) -> Option<IconSource> {
    let declared = file.icon.as_ref().and_then(|location| {
        let text = normalize(&location.path);
        let path = (!text.contains('%'))
            .then(|| prefix.to_unix_path(&text))
            .flatten()
            .filter(|path| path.is_file())?;
        Some(IconSource {
            path,
            index: location.index,
        })
    });
    declared.or_else(|| Some(IconSource::new(executable)))
}

fn suggest_name(
    shortcut_stem: &str,
    folder: Option<&str>,
    executable: &Path,
    executable_stem: &str,
) -> String {
    let usable = |text: &str| text.chars().any(char::is_alphanumeric);
    let stem = shortcut_stem.trim();
    if usable(stem) && !rules::is_generic_name(stem) {
        return stem.to_owned();
    }
    folder
        .map(str::trim)
        .filter(|folder| usable(folder))
        .map(str::to_owned)
        .or_else(|| product_name(executable))
        .unwrap_or_else(|| executable_stem.to_owned())
}

fn product_name(executable: &Path) -> Option<String> {
    let length = fs::metadata(executable).ok()?.len();
    if length > MAX_IMAGE_BYTES {
        return None;
    }
    let bytes = fs::read(executable).ok()?;
    let pe = Pe::parse(&bytes).ok()?;
    let info = pe.resources().ok()?.version_info().ok()??;
    let name = info.product_name()?.trim();
    (!name.is_empty()).then(|| name.to_owned())
}
