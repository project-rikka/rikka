use std::path::PathBuf;

use rikka_nt_abi::NtStatus;

use crate::files::{Location, locate};
use crate::objects::Name;
use crate::registry::Key;
use crate::session::Session;
use crate::text::from_utf16_bytes;

const IMAGE: &str = "ImagePath";
const FILE_SYSTEM: u32 = 2;
const SYSTEM_ROOT: &str = "\\SystemRoot";
pub(super) const SERVICES: &str = "\\Registry\\Machine\\System\\CurrentControlSet\\Services";

const GROUPS: &str = "\\Registry\\Machine\\System\\CurrentControlSet\\Control\\ServiceGroupOrder";
const FIRST_GROUP: &str = "Core";
const TAGS: &str = "\\Registry\\Machine\\System\\CurrentControlSet\\Control\\GroupOrderList";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Turn {
    start: u32,
    group: usize,
    tag: usize,
}

#[derive(Clone, Debug)]
pub(super) struct Service {
    pub(super) name: String,
    pub(super) image: PathBuf,
    is_file_system: bool,
    pub(super) is_added: bool,
}

pub(super) fn named(service: &str) -> String {
    service.rsplit('\\').next().unwrap_or_default().to_owned()
}

fn start_of(key: &Key) -> Option<u32> {
    const LAST_OF_SYSTEM: u32 = 1;
    const DRIVERS: [u32; 2] = [1, FILE_SYSTEM];
    let number = |name: &str| key.value(name).and_then(|value| value.number());
    let is_driver = number("Type").is_some_and(|kind| DRIVERS.contains(&kind));
    number("Start").filter(|&start| is_driver && start <= LAST_OF_SYSTEM)
}

impl Service {
    pub(super) fn starts_with_windows(name: &str) -> bool {
        let path = format!("{SERVICES}\\{name}");
        let key = Session::current().registry.open(None, &path);
        key.is_ok_and(|key| start_of(&key).is_some())
    }

    pub(super) fn turn(name: &str) -> Turn {
        let registry = &Session::current().registry;
        let unknown = Turn {
            start: u32::MAX,
            group: usize::MAX,
            tag: usize::MAX,
        };
        let Ok(service) = registry.open(None, &format!("{SERVICES}\\{name}")) else {
            return unknown;
        };
        let start = start_of(&service).unwrap_or(u32::MAX);
        let group = service.value("Group");
        let group = group.and_then(|group| from_utf16_bytes(&group.data).ok());
        let Some(group) = group else {
            return Turn { start, ..unknown };
        };
        let group = group.trim_end_matches('\0');
        let position = |path: &str, name: &str| registry.open(None, path).ok()?.value(name);
        let groups = position(GROUPS, "List");
        let groups = groups.and_then(|groups| from_utf16_bytes(&groups.data).ok());
        let groups = groups.unwrap_or_default();
        let groups = std::iter::once(FIRST_GROUP).chain(groups.split('\0'));
        let place = groups
            .enumerate()
            .find_map(|(index, known)| known.eq_ignore_ascii_case(group).then_some(index));
        let own = service.value("Tag").and_then(|tag| tag.number());
        let tags = position(TAGS, group).map_or_else(Vec::new, |tags| tags.data);
        let (tags, _) = tags.as_chunks::<4>();
        let tag = tags
            .iter()
            .skip(1)
            .position(|tag| Some(u32::from_le_bytes(*tag)) == own);
        Turn {
            start,
            group: place.unwrap_or(usize::MAX),
            tag: tag.unwrap_or(usize::MAX),
        }
    }

    pub(super) fn is_added_by_name(name: &str) -> bool {
        Self::find(&format!("{SERVICES}\\{name}")).is_ok_and(|service| service.is_added)
    }

    pub(super) fn all_that_start_with_system() -> Vec<String> {
        let session = Session::current();
        let Ok(services) = session.registry.open(None, SERVICES) else {
            return Vec::new();
        };
        let names = services.subkey_names().unwrap_or_default();
        let known = names.iter().filter_map(|name| {
            let key = services.subkey(name).ok()??;
            let start = start_of(&key)?;
            let path = format!("{SERVICES}\\{name}");
            let service = Self::find(&path).ok()?;
            service.is_added.then_some((start, path))
        });
        let mut known: Vec<_> = known.collect();
        known.sort();
        known.into_iter().map(|(_, path)| path).collect()
    }

    pub(super) fn find(path: &str) -> Result<Self, NtStatus> {
        let session = Session::current();
        let key = session.registry.open(None, path)?;
        let name = named(path);
        let kind = key.value("Type").and_then(|kind| kind.number());
        let image = key.value(IMAGE);
        let image = image
            .map(|image| from_utf16_bytes(&image.data))
            .transpose()?;
        let image = image.as_deref().map(|image| image.trim_end_matches('\0'));
        let image = match image {
            None | Some("") => format!("{SYSTEM_ROOT}\\System32\\drivers\\{name}.sys"),
            Some(image) if image.starts_with('\\') => image.to_owned(),
            Some(image) => format!("{SYSTEM_ROOT}\\{image}"),
        };
        let Location::Disk { path: image, .. } = locate(&Name::absolute(image))? else {
            return Err(NtStatus::OBJECT_PATH_INVALID);
        };
        let layers = session.volume.layers();
        let is_added = !layers.is_unchanged(&image);
        let image = layers.actual(&image).into_owned();
        if !image.is_file() {
            return Err(NtStatus::OBJECT_NAME_NOT_FOUND);
        }
        Ok(Self {
            name,
            image,
            is_file_system: kind == Some(FILE_SYSTEM),
            is_added,
        })
    }

    pub(super) fn is_provided(&self) -> bool {
        const SERVER_OF_HTTP: &str = "HTTP";
        !self.is_added && self.name.eq_ignore_ascii_case(SERVER_OF_HTTP)
    }

    pub(super) fn object_path(&self) -> String {
        let folder = if self.is_file_system {
            "FileSystem"
        } else {
            "Driver"
        };
        format!("\\{folder}\\{}", self.name)
    }
}
