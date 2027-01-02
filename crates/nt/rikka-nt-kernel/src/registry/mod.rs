mod journal;
mod mounts;
mod settled;
mod shared;
mod transaction;
mod watching;

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::path::PathBuf;
use std::sync::Arc;

use rikka_nt_abi::NtStatus;
use rikka_nt_files::MappedFile;
use rikka_nt_hive::{Change, Hive, folded};
use rikka_nt_shared::{Mutex, OnceLock};

use self::journal::Journal;
use self::mounts::Mounts;
pub(crate) use self::mounts::{Mount, hive_of};
use self::settled::Layer;
pub(crate) use self::transaction::{OpenKey, Transaction};
use self::watching::{Kind, Watches};
pub(crate) use self::watching::{NOTIFY_ENUM_DIR, WatchPlace};
use crate::drives::SYSTEM_LETTER;
use crate::installation::Setting;
use crate::profile::Profile;
use crate::security::Sid;
use crate::shared_data::system_time;
use crate::volume::Volume;
use crate::{Error, Result, installation, trust};

const REGISTRY_IO_FAILED: NtStatus = NtStatus(0xc000_014d);
const LINK_LIMIT: usize = 32;

pub(crate) mod stored {
    pub(crate) const NOTHING: u32 = 0;
    pub(crate) const TEXT: u32 = 1;
    pub(crate) const EXPANDED_TEXT: u32 = 2;
    pub(crate) const BYTES: u32 = 3;
    pub(crate) const NUMBER: u32 = 4;
    pub(crate) const TEXTS: u32 = 7;
    pub(crate) const LONG_NUMBER: u32 = 11;
}

const USERS: &str = "\\REGISTRY\\USER";

#[derive(Debug)]
enum Contents {
    Mapped(MappedFile),
    Read(Vec<u8>),
}

impl AsRef<[u8]> for Contents {
    fn as_ref(&self) -> &[u8] {
        match self {
            Self::Mapped(mapped) => mapped.as_ref(),
            Self::Read(bytes) => bytes,
        }
    }
}

type SharedHive = Arc<Hive<Contents>>;

#[derive(Clone, Debug)]
pub(crate) struct KeyValue {
    pub(crate) name: String,
    pub(crate) kind: u32,
    pub(crate) data: Vec<u8>,
}

impl KeyValue {
    pub(crate) fn number(&self) -> Option<u32> {
        self.data.as_slice().try_into().ok().map(u32::from_le_bytes)
    }
}

#[derive(Debug, Default)]
struct Changes {
    subkeys: BTreeMap<String, Arc<Key>>,
    names: Option<Arc<[String]>>,
    deleted: BTreeSet<String>,
    written: Option<u64>,
    is_deleted: bool,
}

#[derive(Debug)]
pub(crate) struct Key {
    pub(crate) path: String,
    pub(crate) name: String,
    source: Option<(SharedHive, u32)>,
    layer: Option<Layer>,
    link: Option<String>,
    class: OnceLock<String>,
    values: OnceLock<Mutex<Vec<(String, KeyValue)>>>,
    changes: Mutex<Changes>,
    security: Mutex<Option<Arc<[u8]>>>,
}

fn unreadable(error: rikka_nt_hive::Error) -> NtStatus {
    tracing::warn!("failed to read registry: {error}");
    NtStatus(0xc000_014c)
}

fn has_owner(descriptor: &[u8]) -> bool {
    const OWNER_AT: usize = 4;
    descriptor
        .get(OWNER_AT..OWNER_AT + 4)
        .is_some_and(|owner| owner != [0; 4])
}

fn on_system_drive(kind: u32, mut data: Vec<u8>) -> Vec<u8> {
    const MADE_ON: [u8; 6] = *b"X\0:\0\\\0";
    if matches!(kind, stored::TEXT | stored::EXPANDED_TEXT | stored::TEXTS) {
        for at in (0..data.len().saturating_sub(MADE_ON.len() - 1)).step_by(2) {
            if data[at..at + MADE_ON.len()].eq_ignore_ascii_case(&MADE_ON) {
                data[at] = b'C';
            }
        }
    }
    data
}

fn put(values: &mut Vec<(String, KeyValue)>, value: KeyValue) {
    let name = folded(&value.name);
    match values.iter_mut().find(|(known, _)| *known == name) {
        Some((_, known)) => (known.kind, known.data) = (value.kind, value.data),
        None => values.push((name, value)),
    }
}

impl Key {
    fn new(
        path: String,
        source: Option<(SharedHive, u32)>,
        layer: Option<Layer>,
        link: Option<String>,
    ) -> Arc<Self> {
        let name = path.rsplit('\\').next().unwrap_or_default().to_owned();
        Arc::new(Self {
            path,
            name,
            source,
            layer,
            link,
            class: OnceLock::new(),
            values: OnceLock::new(),
            changes: Mutex::default(),
            security: Mutex::default(),
        })
    }

    pub(crate) fn subkey(&self, name: &str) -> Result<Option<Arc<Self>>, NtStatus> {
        let name_folded = folded(name);
        let mut changes = self.changes.lock();
        if let Some(found) = changes.subkeys.get(&name_folded) {
            return Ok(Some(found.clone()));
        }
        if changes.deleted.contains(&name_folded) {
            return Ok(None);
        }
        let found = self.stored(name, &name_folded).map_err(unreadable)?;
        if let Some(key) = &found {
            changes.subkeys.insert(name_folded, key.clone());
        }
        Ok(found)
    }

    fn stored(&self, name: &str, name_folded: &str) -> rikka_nt_hive::Result<Option<Arc<Self>>> {
        let layer = self.layer_below(name)?;
        let hides = |own: &Layer| own.marks.subkeys.contains(name_folded);
        let is_hidden = self.layer.as_ref().is_some_and(hides)
            || layer.as_ref().is_some_and(|layer| layer.marks.is_new);
        let source = match &self.source {
            Some((hive, offset)) if !is_hidden => hive
                .key(*offset)?
                .subkey(name)?
                .map(|key| (hive.clone(), key)),
            _ => None,
        };
        let name = match (&source, &layer) {
            (Some((_, key)), _) => key.name()?,
            (None, Some(layer)) => layer.key()?.name()?,
            (None, None) => return Ok(None),
        };
        let source = source
            .as_ref()
            .map(|(hive, key)| (hive.clone(), key.offset()));
        let path = format!("{}\\{name}", self.path);
        Ok(Some(Self::new(path, source, layer, None)))
    }

    fn layer_below(&self, name: &str) -> rikka_nt_hive::Result<Option<Layer>> {
        let below = self.layer.as_ref().map(|layer| layer.below(name));
        below.transpose().map(Option::flatten)
    }

    pub(crate) fn add(&self, name: &str, link: Option<String>) -> Arc<Self> {
        let key = Self::new(format!("{}\\{name}", self.path), None, None, link);
        let mut changes = self.changes.lock();
        changes.names = None;
        changes.deleted.remove(&folded(name));
        changes.subkeys.insert(folded(name), key.clone());
        changes.written = Some(system_time() as u64);
        key
    }

    fn attach(
        &self,
        name: &str,
        hive: Option<SharedHive>,
    ) -> Result<Arc<Self>, rikka_nt_hive::Error> {
        let source = match hive {
            Some(hive) => {
                let root = hive.root()?.offset();
                Some((hive, root))
            }
            None => None,
        };
        let path = format!("{}\\{name}", self.path);
        let key = Self::new(path, source, self.layer_below(name)?, None);
        let mut changes = self.changes.lock();
        changes.names = None;
        changes.subkeys.insert(folded(name), key.clone());
        Ok(key)
    }

    pub(crate) fn subkey_names(&self) -> Result<Arc<[String]>, NtStatus> {
        let mut changes = self.changes.lock();
        if let Some(names) = &changes.names {
            return Ok(names.clone());
        }
        let mut names = BTreeMap::new();
        if let Some((hive, offset)) = &self.source {
            for key in hive
                .key(*offset)
                .and_then(|key| key.subkeys())
                .map_err(unreadable)?
            {
                let name = key.name().map_err(unreadable)?;
                names.insert(folded(&name), name);
            }
        }
        if let Some(layer) = &self.layer {
            for hidden in &layer.marks.subkeys {
                names.remove(hidden);
            }
            for key in layer
                .key()
                .and_then(|key| key.subkeys())
                .map_err(unreadable)?
            {
                let name = key.name().map_err(unreadable)?;
                names.entry(folded(&name)).or_insert(name);
            }
        }
        for deleted in &changes.deleted {
            names.remove(deleted);
        }
        for (name_folded, key) in &changes.subkeys {
            names.insert(name_folded.clone(), key.name.clone());
        }
        let names = names.into_values().collect::<Arc<[String]>>();
        changes.names = Some(names.clone());
        Ok(names)
    }

    fn loaded_values(&self) -> &Mutex<Vec<(String, KeyValue)>> {
        self.values.get_or_init(|| {
            Mutex::new(self.stored_values().unwrap_or_else(|error| {
                tracing::warn!(path = self.path, "failed to read registry values: {error}");
                Vec::new()
            }))
        })
    }

    fn stored_values(&self) -> rikka_nt_hive::Result<Vec<(String, KeyValue)>> {
        let mut values = Vec::new();
        if let Some((hive, offset)) = &self.source {
            for value in hive.key(*offset)?.values()? {
                let name = folded(&value.name);
                let is_hidden = self
                    .layer
                    .as_ref()
                    .is_some_and(|layer| layer.marks.values.contains(&name));
                if !is_hidden {
                    let known = KeyValue {
                        name: value.name,
                        kind: value.kind,
                        data: on_system_drive(value.kind, value.data.into_owned()),
                    };
                    values.push((name, known));
                }
            }
        }
        if let Some(layer) = &self.layer {
            for value in layer.values()? {
                put(&mut values, value);
            }
        }
        Ok(values)
    }

    pub(crate) fn class(&self) -> &str {
        self.class.get_or_init(|| {
            let changed = self.layer.as_ref();
            changed
                .and_then(|layer| layer.key().ok()?.class().ok()?)
                .or_else(|| {
                    let (hive, offset) = self.source.as_ref()?;
                    hive.key(*offset).ok()?.class().ok()?
                })
                .unwrap_or_default()
        })
    }

    pub(crate) fn values(&self) -> Vec<KeyValue> {
        let values = self.loaded_values().lock();
        values.iter().map(|(_, value)| value.clone()).collect()
    }

    pub(crate) fn value_at(&self, index: usize) -> Option<KeyValue> {
        let values = self.loaded_values().lock();
        values.get(index).map(|(_, value)| value.clone())
    }

    pub(crate) fn value(&self, name: &str) -> Option<KeyValue> {
        let name = folded(name);
        let values = self.loaded_values().lock();
        let found = values.iter().find(|(known, _)| *known == name);
        found.map(|(_, value)| value.clone())
    }

    pub(crate) fn set_value(&self, name: String, kind: u32, data: Vec<u8>) {
        put(
            &mut self.loaded_values().lock(),
            KeyValue { name, kind, data },
        );
        self.changes.lock().written = Some(system_time() as u64);
    }

    pub(crate) fn preset_value(&self, name: String, kind: u32, data: Vec<u8>) {
        let name_folded = folded(&name);
        if !(self.layer.as_ref()).is_some_and(|layer| layer.decides(&name_folded)) {
            self.set_value(name, kind, data);
        }
    }

    fn delete_value(&self, name: &str) {
        let name = folded(name);
        let mut values = self.loaded_values().lock();
        values.retain(|(known, _)| *known != name);
        drop(values);
        self.changes.lock().written = Some(system_time() as u64);
    }

    pub(crate) fn written(&self) -> u64 {
        let changed = self.changes.lock().written;
        changed
            .or_else(|| {
                if let Some(layer) = &self.layer {
                    return layer.key().and_then(|key| key.written()).ok();
                }
                let (hive, offset) = self.source.as_ref()?;
                hive.key(*offset).and_then(|key| key.written()).ok()
            })
            .unwrap_or_default()
    }

    pub(crate) fn security(&self) -> Option<Arc<[u8]>> {
        let given = self.security.lock().clone();
        given
            .or_else(|| {
                let marks = &self.layer.as_ref()?.marks;
                marks.security.as_deref().map(Arc::from)
            })
            .or_else(|| {
                let (hive, offset) = self.source.as_ref()?;
                let descriptor = hive.key(*offset).ok()?.security().ok()??;
                has_owner(descriptor).then(|| descriptor.into())
            })
    }

    pub(crate) fn is_deleted(&self) -> bool {
        self.changes.lock().is_deleted
    }
}

#[derive(Debug)]
pub(crate) struct Registry {
    root: Arc<Key>,
    watches: Watches,
    journal: Journal,
    mounts: Mounts,
}

fn load(path: PathBuf) -> Result<SharedHive> {
    let read = |source| Error::Read {
        path: path.clone(),
        source,
    };
    let file = File::open(&path).map_err(read)?;
    Hive::new(Contents::Mapped(MappedFile::new(&file).map_err(read)?))
        .map(Arc::new)
        .map_err(|source| Error::Hive { path, source })
}

fn attach_person(users: &Arc<Key>, person: &Sid, profile: &Profile) -> Result<()> {
    let name = person.to_text();
    let settings = load(profile.settings.clone())?;
    let unusable = |source| Error::Hive {
        path: profile.settings.clone(),
        source,
    };
    users.attach(&name, Some(settings)).map_err(unusable)?;
    let classes = format!("{name}_Classes");
    users.attach(&classes, None).map_err(unusable)?;
    Ok(())
}

const OLDER_FRAMEWORK: &str = "Windows\\Microsoft.NET\\Framework64\\v2.0.50727\\mscorwks.dll";

impl Registry {
    pub(crate) fn load(volume: &Volume, profile: &Profile, person: Option<&Sid>) -> Result<Self> {
        const DRIVERS: &str = "DRIVERS";
        let hive = |name: &str| format!("Windows\\System32\\config\\{name}");
        let system = |name: &str| load(volume.place(&hive(name)));
        let unusable = |name: &str| {
            let path = name.into();
            move |source| Error::Hive { path, source }
        };
        let folder = volume.resolve("\\");
        let read = |source| Error::Read {
            path: folder.clone(),
            source,
        };
        let journal = Journal::open(&folder).map_err(read)?;
        let layer = settled::load(&folder).map_err(read)?;
        let root = Key::new("\\REGISTRY".to_owned(), None, layer, None);
        let machine = root.attach("MACHINE", None).map_err(unusable("MACHINE"))?;
        let user = root.attach("USER", None).map_err(unusable("USER"))?;
        root.add("A", None);
        for name in ["SYSTEM", "SOFTWARE", "SAM", "SECURITY"] {
            machine
                .attach(name, Some(system(name)?))
                .map_err(unusable(name))?;
        }
        if volume.place(&hive(DRIVERS)).exists() {
            machine
                .attach(DRIVERS, Some(system(DRIVERS)?))
                .map_err(unusable(DRIVERS))?;
        }
        for name in [".DEFAULT", "S-1-5-18"] {
            user.attach(name, Some(system("DEFAULT")?))
                .map_err(unusable(name))?;
        }
        if let Some(person) = person {
            attach_person(&user, person, profile)?;
        }
        if let Ok(Some(system)) = machine.subkey("SYSTEM") {
            system.add(
                "CurrentControlSet",
                Some("\\REGISTRY\\MACHINE\\SYSTEM\\ControlSet001".to_owned()),
            );
        }
        if let Ok(Some(system)) = machine.subkey("SYSTEM") {
            crate::demand::leave_idle(&system)?;
        }
        if let Ok(Some(software)) = machine.subkey("SOFTWARE") {
            shared::link(&software)?;
        }
        let registry = Self {
            root,
            watches: Watches::default(),
            journal,
            mounts: Mounts::default(),
        };
        registry.set_up(installation::settings(installation::installed_at(
            &volume.resolve("\\Windows"),
        )));
        registry.set_up(trust::settings());
        if !volume.place(OLDER_FRAMEWORK).exists() {
            registry.set_up(installation::newest_framework());
        }
        for path in installation::PATHS_OF_IMAGE {
            registry.move_to_system_drive(path);
        }
        if let Some(person) = person {
            registry.set_up(installation::completion());
            registry.set_up(profile.registry_values(person));
        }
        registry.follow();
        if let Some(person) = person
            && let Err(status) = registry.link_classes(&person.to_text())
        {
            tracing::error!(%status, "failed to link classes of person");
        }
        if let Ok(system) = registry.open(None, "\\REGISTRY\\MACHINE\\SYSTEM") {
            crate::demand::declare_dependencies(&system)?;
        }
        Ok(registry)
    }

    fn link_classes(&self, person: &str) -> Result<(), NtStatus> {
        const NAME: &str = "Classes";
        let classes = format!("{USERS}\\{person}_Classes");
        let software = self.ensure(&format!("{USERS}\\{person}\\Software"))?;
        if let Some(apart) = software.subkey(NAME)? {
            self.copy(&apart, &classes)?;
            self.delete_tree(&apart)?;
        }
        software.add(NAME, Some(classes));
        Ok(())
    }

    pub(crate) fn set_up(&self, settings: Vec<Setting>) {
        for (path, name, kind, data) in settings {
            match self.preset_key(&path) {
                Ok(Some(key)) => key.preset_value(name, kind, data),
                Ok(None) => {}
                Err(status) => tracing::warn!(%status, path, "failed to set up registry"),
            }
        }
    }

    fn move_to_system_drive(&self, path: &str) {
        let Ok(key) = self.open(None, path) else {
            return;
        };
        for value in key.values() {
            if let Some(file) = value.name.strip_prefix(installation::DRIVE_OF_IMAGE) {
                key.delete_value(&value.name);
                key.preset_value(format!("{SYSTEM_LETTER}:{file}"), value.kind, value.data);
            }
        }
    }

    fn preset_key(&self, path: &str) -> Result<Option<Arc<Key>>, NtStatus> {
        let (mut key, missing) = self.walk(None, path)?;
        for name in missing.split('\\').filter(|name| !name.is_empty()) {
            let hides =
                |layer: &Layer| layer.marks.is_new || layer.marks.subkeys.contains(&folded(name));
            if key.layer.as_ref().is_some_and(hides) {
                return Ok(None);
            }
            key = key.add(name, None);
        }
        Ok(Some(key))
    }

    pub(crate) fn follow(&self) {
        if let Err(error) = self.journal.follow(|change| self.apply(change)) {
            tracing::error!("failed to follow registry: {error}");
        }
    }

    fn record(&self, change: &Change) -> Result<(), NtStatus> {
        if self.change_mounted(change) {
            return Ok(());
        }
        self.journal.append(change).map_err(|error| {
            tracing::error!("failed to write registry: {error}");
            REGISTRY_IO_FAILED
        })?;
        self.follow();
        Ok(())
    }

    fn apply(&self, change: Change) {
        let changed = match change {
            Change::CreateKey { path, class, .. } => self.ensure(&path).map(|key| {
                if !class.is_empty() {
                    let _ = key.class.set(class);
                }
                let parent = path.rsplit_once('\\').map(|(parent, _)| parent.to_owned());
                (parent.unwrap_or(path), Kind::Subkeys)
            }),
            Change::DeleteKey { path } => self.remove(&path).map(|parent| {
                self.watches.deleted(&path);
                (parent, Kind::Subkeys)
            }),
            Change::SetValue {
                path,
                name,
                kind,
                data,
            } => self.ensure(&path).map(|key| {
                key.set_value(name, kind, data);
                (path, Kind::Values)
            }),
            Change::DeleteValue { path, name } => self.walk(None, &path).map(|(key, missing)| {
                if missing.is_empty() {
                    key.delete_value(&name);
                }
                (path, Kind::Values)
            }),
            Change::SetSecurity { path, descriptor } => self.ensure(&path).map(|key| {
                *key.security.lock() = Some(descriptor.into());
                (path, Kind::Security)
            }),
        };
        match changed {
            Ok((path, kind)) => self.watches.changed(&path, kind),
            Err(status) => tracing::warn!(%status, "failed to apply registry change"),
        }
    }

    pub(crate) fn ensure(&self, path: &str) -> Result<Arc<Key>, NtStatus> {
        let (mut key, missing) = self.walk(None, path)?;
        for name in missing.split('\\').filter(|name| !name.is_empty()) {
            key = key.add(name, None);
        }
        Ok(key)
    }

    fn remove(&self, path: &str) -> Result<String, NtStatus> {
        let (parent, name) = path.rsplit_once('\\').ok_or(NtStatus::CANNOT_DELETE)?;
        let (above, missing) = self.walk(None, parent)?;
        if missing.is_empty() {
            if let Some(key) = above.subkey(name)? {
                key.changes.lock().is_deleted = true;
            }
            let mut changes = above.changes.lock();
            changes.names = None;
            changes.subkeys.remove(&folded(name));
            changes.deleted.insert(folded(name));
        }
        Ok(parent.to_owned())
    }

    pub(crate) fn set_value(
        &self,
        key: &Key,
        name: String,
        kind: u32,
        data: Vec<u8>,
    ) -> Result<(), NtStatus> {
        let is_same = key
            .value(&name)
            .is_some_and(|known| known.kind == kind && known.data == data);
        let change = Change::SetValue {
            path: key.path.clone(),
            name,
            kind,
            data,
        };
        if is_same {
            self.apply(change);
            return Ok(());
        }
        self.record(&change)
    }

    pub(crate) fn set_security(&self, key: &Key, descriptor: Vec<u8>) -> Result<(), NtStatus> {
        if key.security().as_deref() == Some(&descriptor) {
            return Ok(());
        }
        self.record(&Change::SetSecurity {
            path: key.path.clone(),
            descriptor,
        })
    }

    pub(crate) fn delete_value(&self, key: &Key, name: String) -> Result<(), NtStatus> {
        if key.value(&name).is_none() {
            return Err(NtStatus::OBJECT_NAME_NOT_FOUND);
        }
        self.record(&Change::DeleteValue {
            path: key.path.clone(),
            name,
        })
    }

    pub(crate) fn watch(
        &self,
        open: &OpenKey,
        others: &[Arc<Key>],
        covers_subtree: bool,
        kinds: u32,
    ) -> WatchPlace {
        if open.watch.get().is_none() {
            let others = others.iter().map(|key| &**key);
            let keys: Vec<_> = std::iter::once(&*open.key).chain(others).collect();
            self.watches
                .begin(&open.watch, &keys, covers_subtree, kinds);
        }
        open.watch.clone()
    }

    fn walk(&self, from: Option<&Arc<Key>>, path: &str) -> Result<(Arc<Key>, String), NtStatus> {
        let mut at = match from {
            Some(key) => key.clone(),
            None => self.root.clone(),
        };
        let mut rest = path.trim_matches('\\').to_owned();
        if from.is_none() {
            let (first, after) = rest.split_once('\\').unwrap_or((&rest, ""));
            if !first.eq_ignore_ascii_case("REGISTRY") {
                return Err(NtStatus::OBJECT_PATH_SYNTAX_BAD);
            }
            rest = after.trim_start_matches('\\').to_owned();
        }
        let mut links = 0;
        while !rest.is_empty() {
            let (first, after) = rest.split_once('\\').unwrap_or((&rest, ""));
            let Some(found) = at.subkey(first)? else {
                break;
            };
            let after = after.trim_start_matches('\\').to_owned();
            if let Some(target) = &found.link {
                links += 1;
                if links > LINK_LIMIT {
                    return Err(NtStatus::OBJECT_PATH_INVALID);
                }
                let target = target
                    .strip_prefix("\\REGISTRY\\")
                    .ok_or(NtStatus::OBJECT_PATH_INVALID)?;
                rest = format!("{target}\\{after}")
                    .trim_end_matches('\\')
                    .to_owned();
                at = self.root.clone();
            } else {
                at = found;
                rest = after;
            }
        }
        Ok((at, rest))
    }

    pub(crate) fn open(&self, from: Option<&Arc<Key>>, path: &str) -> Result<Arc<Key>, NtStatus> {
        self.follow();
        let (key, missing) = self.walk(from, path)?;
        if missing.is_empty() {
            Ok(key)
        } else {
            Err(NtStatus::OBJECT_NAME_NOT_FOUND)
        }
    }

    pub(crate) fn create(
        &self,
        from: Option<&Arc<Key>>,
        path: &str,
        is_volatile: bool,
        class: &str,
    ) -> Result<(Arc<Key>, bool), NtStatus> {
        let (parent, missing) = self.walk(from, path)?;
        if missing.is_empty() {
            return Ok((parent, false));
        }
        if missing.contains('\\') {
            return Err(NtStatus::OBJECT_NAME_NOT_FOUND);
        }
        let path = format!("{}\\{missing}", parent.path);
        self.record(&Change::CreateKey {
            path,
            is_volatile,
            class: class.to_owned(),
        })?;
        Ok((self.open(Some(&parent), &missing)?, true))
    }

    pub(crate) fn restore(&self, key: &Arc<Key>, bytes: Vec<u8>) -> Result<(), NtStatus> {
        let hive = Hive::new(bytes).map_err(unreadable)?;
        for name in key.subkey_names()?.iter() {
            if let Some(below) = key.subkey(name)? {
                self.delete_tree(&below)?;
            }
        }
        for value in key.values() {
            self.delete_value(key, value.name)?;
        }
        self.fill(&key.path, &hive.root().map_err(unreadable)?)
    }

    fn fill(&self, path: &str, from: &rikka_nt_hive::Key<'_>) -> Result<(), NtStatus> {
        for value in from.values().map_err(unreadable)? {
            self.record(&Change::SetValue {
                path: path.to_owned(),
                name: value.name,
                kind: value.kind,
                data: value.data.into_owned(),
            })?;
        }
        for below in from.subkeys().map_err(unreadable)? {
            let path = format!("{path}\\{}", below.name().map_err(unreadable)?);
            self.record(&Change::CreateKey {
                path: path.clone(),
                is_volatile: false,
                class: below.class().map_err(unreadable)?.unwrap_or_default(),
            })?;
            self.fill(&path, &below)?;
        }
        Ok(())
    }

    pub(crate) fn rename(&self, key: &Arc<Key>, name: &str) -> Result<(), NtStatus> {
        let (parent, _) = key.path.rsplit_once('\\').ok_or(NtStatus::ACCESS_DENIED)?;
        let target = format!("{parent}\\{name}");
        if self.open(None, &target).is_ok() {
            return Err(NtStatus::OBJECT_NAME_COLLISION);
        }
        self.copy(key, &target)?;
        self.delete_tree(key)
    }

    fn copy(&self, key: &Arc<Key>, target: &str) -> Result<(), NtStatus> {
        self.record(&Change::CreateKey {
            path: target.to_owned(),
            is_volatile: false,
            class: key.class().to_owned(),
        })?;
        if let Some(descriptor) = key.security() {
            self.record(&Change::SetSecurity {
                path: target.to_owned(),
                descriptor: descriptor.to_vec(),
            })?;
        }
        for KeyValue { name, kind, data } in key.values() {
            let path = target.to_owned();
            self.record(&Change::SetValue {
                path,
                name,
                kind,
                data,
            })?;
        }
        for name in key.subkey_names()?.iter() {
            if let Some(below) = key.subkey(name)? {
                self.copy(&below, &format!("{target}\\{name}"))?;
            }
        }
        Ok(())
    }

    pub(crate) fn delete_tree(&self, key: &Arc<Key>) -> Result<(), NtStatus> {
        for name in key.subkey_names()?.iter() {
            if let Some(below) = key.subkey(name)? {
                self.delete_tree(&below)?;
            }
        }
        self.delete(key)
    }

    pub(crate) fn delete(&self, key: &Arc<Key>) -> Result<(), NtStatus> {
        if !key.subkey_names()?.is_empty() {
            return Err(NtStatus::CANNOT_DELETE);
        }
        self.record(&Change::DeleteKey {
            path: key.path.clone(),
        })
    }
}
