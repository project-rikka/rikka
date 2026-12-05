use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use tempfile::TempDir;
use windows_library::{App, Target};
use windows_prefix::{Prefix, PrefixId, Prefixes, UserFolder};

const HAS_LINK_INFO: u32 = 1 << 1;
const HAS_WORKING_DIR: u32 = 1 << 4;
const HAS_ARGUMENTS: u32 = 1 << 5;
const HAS_ICON_LOCATION: u32 = 1 << 6;
const IS_UNICODE: u32 = 1 << 7;
const HEADER_SIZE: usize = 0x4c;
const LINK_INFO_HEADER: usize = 0x24;

pub(crate) const APP_EXE: &str = "tests/data/app.exe";
pub(crate) const APP_ICO: &str = "tests/data/app.ico";

pub(crate) fn data_path(name: &str) -> PathBuf {
    PathBuf::from("apps/system/windows/crates/windows-library").join(name)
}

pub(crate) fn fixture_bytes(name: &str) -> Vec<u8> {
    let path = data_path(name);
    fs::read(&path).unwrap_or_else(|error| panic!("failed to read {}: {error}", path.display()))
}

pub(crate) fn prefix_id(text: &str) -> PrefixId {
    PrefixId::new(text).unwrap()
}

pub(crate) fn host_app(name: &str) -> App {
    App::new(
        name,
        prefix_id("pfx"),
        Target::Host {
            path: PathBuf::from("/games/game.exe"),
        },
    )
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Place {
    CommonStartMenu,
    UserStartMenu,
    PublicDesktop,
    UserDesktop,
}

pub(crate) struct Fixture {
    pub(crate) dir: TempDir,
    pub(crate) prefix: Prefix,
}

impl Fixture {
    pub(crate) fn new() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let prefix = Prefixes::new(dir.path().join("prefixes"))
            .create("fixture")
            .unwrap()
            .prefix;
        fs::create_dir_all(prefix.drive_c().join("windows/system32")).unwrap();
        fs::create_dir_all(prefix.dosdevices()).unwrap();
        symlink("../drive_c", prefix.dosdevices().join("c:")).unwrap();
        symlink("/", prefix.dosdevices().join("z:")).unwrap();
        Fixture { dir, prefix }
    }

    pub(crate) fn install(&self, windows_path: &str) -> PathBuf {
        let relative = windows_path[3..].replace('\\', "/");
        let path = self.prefix.drive_c().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, fixture_bytes(APP_EXE)).unwrap();
        path
    }

    pub(crate) fn write_file(&self, windows_path: &str, bytes: &[u8]) -> PathBuf {
        let relative = windows_path[3..].replace('\\', "/");
        let path = self.prefix.drive_c().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
        path
    }

    pub(crate) fn folder(&self, place: Place) -> PathBuf {
        match place {
            Place::CommonStartMenu => self.prefix.common_start_menu(),
            Place::UserStartMenu => self.prefix.user_start_menu(),
            Place::PublicDesktop => self.prefix.drive_c().join("users/Public/Desktop"),
            Place::UserDesktop => self.prefix.user_folder(UserFolder::Desktop),
        }
    }

    pub(crate) fn shortcut(&self, place: Place, relative: &str, link: &Link) -> PathBuf {
        self.shortcut_bytes(place, relative, &link.build())
    }

    pub(crate) fn shortcut_bytes(&self, place: Place, relative: &str, bytes: &[u8]) -> PathBuf {
        let path = self.folder(place).join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
        path
    }

    pub(crate) fn windows_label(&self, path: &Path) -> String {
        self.prefix.to_windows_path(path).unwrap()
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Link {
    target: Option<String>,
    arguments: Option<String>,
    working_directory: Option<String>,
    icon: Option<(String, i32)>,
}

impl Link {
    pub(crate) fn to(target: &str) -> Link {
        Link {
            target: Some(target.to_owned()),
            arguments: None,
            working_directory: None,
            icon: None,
        }
    }

    pub(crate) fn without_target() -> Link {
        Link {
            target: None,
            arguments: None,
            working_directory: None,
            icon: None,
        }
    }

    pub(crate) fn arguments(mut self, arguments: &str) -> Link {
        self.arguments = Some(arguments.to_owned());
        self
    }

    pub(crate) fn working_directory(mut self, directory: &str) -> Link {
        self.working_directory = Some(directory.to_owned());
        self
    }

    pub(crate) fn icon(mut self, path: &str, index: i32) -> Link {
        self.icon = Some((path.to_owned(), index));
        self
    }

    pub(crate) fn build(&self) -> Vec<u8> {
        let mut flags = IS_UNICODE;
        let mut sections = Vec::new();
        if let Some(target) = &self.target {
            flags |= HAS_LINK_INFO;
            sections.extend(link_info(target));
        }
        for (flag, text) in [
            (HAS_WORKING_DIR, self.working_directory.as_deref()),
            (HAS_ARGUMENTS, self.arguments.as_deref()),
            (
                HAS_ICON_LOCATION,
                self.icon.as_ref().map(|icon| icon.0.as_str()),
            ),
        ] {
            if let Some(text) = text {
                flags |= flag;
                sections.extend((text.encode_utf16().count() as u16).to_le_bytes());
                sections.extend(wide(text));
            }
        }
        let icon_index = self.icon.as_ref().map_or(0, |icon| icon.1);
        let mut out = header(flags, icon_index);
        out.extend(sections);
        out.extend(0u32.to_le_bytes());
        out
    }
}

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

fn header(flags: u32, icon_index: i32) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend(0x4cu32.to_le_bytes());
    out.extend([
        0x01, 0x14, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x46,
    ]);
    out.extend(flags.to_le_bytes());
    out.extend(0x20u32.to_le_bytes());
    out.extend([0; 24]);
    out.extend(0u32.to_le_bytes());
    out.extend(icon_index.to_le_bytes());
    out.extend(1u32.to_le_bytes());
    out.extend([0; 12]);
    assert_eq!(out.len(), HEADER_SIZE);
    out
}

fn link_info(path: &str) -> Vec<u8> {
    let mut body = Vec::new();
    let mut place = |bytes: &[u8]| {
        let at = LINK_INFO_HEADER + body.len();
        body.extend_from_slice(bytes);
        at as u32
    };
    let volume = place(&[0x10, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0x10, 0, 0, 0, 0]);
    let base_ansi = place(&[path.as_bytes(), &[0]].concat());
    let suffix_ansi = place(&[0]);
    let base_wide = place(&[wide(path), vec![0, 0]].concat());
    let mut out = Vec::new();
    out.extend(((LINK_INFO_HEADER + body.len()) as u32).to_le_bytes());
    out.extend((LINK_INFO_HEADER as u32).to_le_bytes());
    out.extend(1u32.to_le_bytes());
    out.extend(volume.to_le_bytes());
    out.extend(base_ansi.to_le_bytes());
    out.extend(0u32.to_le_bytes());
    out.extend(suffix_ansi.to_le_bytes());
    out.extend(base_wide.to_le_bytes());
    out.extend(0u32.to_le_bytes());
    out.extend(body);
    out
}
