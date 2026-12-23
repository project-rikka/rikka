use std::path::{Path, PathBuf};

use rikka_fs::normalized;

use crate::config::BottleConfig;

const PREFIX: &str = "prefix";
const ICONS: &str = "icons";
const LOGS: &str = "logs";
const SHADER_CACHE: &str = "shadercache";
const USER: &str = "steamuser";
const MOST_LINKS: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bottle {
    pub id: String,
    pub path: PathBuf,
    pub config: BottleConfig,
}

impl Bottle {
    #[must_use]
    pub fn prefix(&self) -> PathBuf {
        self.path.join(PREFIX)
    }

    #[must_use]
    pub fn drive_c(&self) -> PathBuf {
        self.prefix().join("drive_c")
    }

    pub fn prepare_prefix(&self, login: &str) -> std::io::Result<()> {
        let prefix = self.prefix();
        for folder in [
            prefix.join("shadercache"),
            prefix.join("gstreamer-1.0"),
            self.logs(),
            self.shader_cache(),
        ] {
            std::fs::create_dir_all(folder)?;
        }
        let pfx = prefix.join("pfx");
        if !pfx.is_dir() {
            let _ = std::fs::remove_file(&pfx);
            std::os::unix::fs::symlink(".", &pfx)?;
        }
        let tracked = prefix.join("tracked_files");
        if !tracked.exists() {
            std::fs::write(&tracked, b"")?;
        }
        let users = self.drive_c().join("users");
        let steam = users.join(USER);
        let person = users.join(login);
        if login.is_empty() || login == USER || login.contains('/') {
            return std::fs::create_dir_all(steam);
        }
        match (
            steam.symlink_metadata().is_ok(),
            person.symlink_metadata().is_ok(),
        ) {
            (false, false) => {
                std::fs::create_dir_all(&steam)?;
                std::os::unix::fs::symlink(USER, &person)
            }
            (false, true) if person.is_dir() => std::os::unix::fs::symlink(login, &steam),
            (true, false) => std::os::unix::fs::symlink(USER, &person),
            _ => Ok(()),
        }
    }

    #[must_use]
    pub fn icons(&self) -> PathBuf {
        self.path.join(ICONS)
    }

    #[must_use]
    pub fn icon(&self, program: &str) -> PathBuf {
        self.icons().join(format!("{program}.png"))
    }

    #[must_use]
    pub fn logs(&self) -> PathBuf {
        self.path.join(LOGS)
    }

    #[must_use]
    pub fn shader_cache(&self) -> PathBuf {
        self.path.join(SHADER_CACHE)
    }

    #[must_use]
    pub fn unix_path(&self, windows: &str) -> Option<PathBuf> {
        let expanded = self.expand(windows);
        if expanded.starts_with('/') {
            return Some(PathBuf::from(expanded));
        }
        let mut parts = expanded.split(['\\', '/']).filter(|part| !part.is_empty());
        let drive = parts.next()?;
        if drive.len() != 2 || !drive.ends_with(':') || !drive.as_bytes()[0].is_ascii_alphabetic() {
            return None;
        }
        let device = self
            .prefix()
            .join("dosdevices")
            .join(drive.to_ascii_lowercase());
        let root = resolve_link(&device)?;
        Some(find_case_insensitive(&root, parts))
    }

    #[must_use]
    pub fn windows_path(&self, unix: &Path) -> String {
        if let Ok(rest) = unix.strip_prefix(self.drive_c()) {
            return format!("C:\\{}", rest.to_string_lossy().replace('/', "\\"));
        }
        format!("Z:{}", unix.to_string_lossy().replace('/', "\\"))
    }

    fn expand(&self, path: &str) -> String {
        let user = format!("C:\\users\\{USER}");
        let roaming = format!("{user}\\AppData\\Roaming");
        let local = format!("{user}\\AppData\\Local");
        let known = [
            ("%ProgramFiles%", "C:\\Program Files".to_owned()),
            ("%ProgramFiles(x86)%", "C:\\Program Files (x86)".to_owned()),
            ("%ProgramW6432%", "C:\\Program Files".to_owned()),
            (
                "%CommonProgramFiles%",
                "C:\\Program Files\\Common Files".to_owned(),
            ),
            ("%ProgramData%", "C:\\ProgramData".to_owned()),
            ("%ALLUSERSPROFILE%", "C:\\ProgramData".to_owned()),
            ("%PUBLIC%", "C:\\users\\Public".to_owned()),
            ("%SystemRoot%", "C:\\windows".to_owned()),
            ("%windir%", "C:\\windows".to_owned()),
            ("%SystemDrive%", "C:".to_owned()),
            ("%APPDATA%", roaming),
            ("%LOCALAPPDATA%", local),
            ("%USERPROFILE%", user),
        ];
        let mut out = path.trim().trim_matches('"').to_owned();
        for (variable, value) in known {
            while let Some(at) = find_ignoring_case(&out, variable) {
                out.replace_range(at..at + variable.len(), &value);
            }
        }
        out
    }
}

fn find_ignoring_case(text: &str, needle: &str) -> Option<usize> {
    text.to_ascii_lowercase().find(&needle.to_ascii_lowercase())
}

fn resolve_link(device: &Path) -> Option<PathBuf> {
    let mut current = device.to_path_buf();
    for _ in 0..MOST_LINKS {
        match std::fs::read_link(&current) {
            Ok(target) => {
                current = match target.is_absolute() {
                    true => target,
                    false => normalized(&current.parent()?.join(target)),
                };
            }
            Err(_) => return current.is_dir().then_some(current),
        }
    }
    None
}

fn find_case_insensitive<'a>(root: &Path, parts: impl Iterator<Item = &'a str>) -> PathBuf {
    let mut path = root.to_path_buf();
    for part in parts {
        let exact = path.join(part);
        if exact.symlink_metadata().is_ok() {
            path = exact;
            continue;
        }
        let matched = std::fs::read_dir(&path).ok().and_then(|entries| {
            entries.filter_map(Result::ok).find(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .eq_ignore_ascii_case(part)
            })
        });
        path = match matched {
            Some(entry) => entry.path(),
            None => exact,
        };
    }
    path
}
