use std::collections::BTreeMap;
use std::sync::{Arc, Weak};

use rikka_nt_abi::{Handle, NtStatus, ObjectAttributes, UnicodeString};
use rikka_nt_hive::folded;
use rikka_nt_shared::Mutex;

use super::known_dlls::KnownDlls;
use super::{Event, Foreign, Object, SectionContents};
use crate::cpu::{User, copy_in};
use crate::devices::{BUILT_IN_DEVICES, BUILT_IN_DRIVERS};
use crate::objects::Section;
use crate::parts::Parts;
use crate::ports::{Keeper, Port};
use crate::process::Process;
use crate::session::Session;
use crate::subsystem::ObjectRef;
use crate::text::from_utf16_bytes;
use crate::{monitor, power, stations};

const LINK_LIMIT: usize = 32;

/// Reads a counted string of user mode.
pub fn read_text(at: User<UnicodeString>) -> Result<String, NtStatus> {
    let string = at.read()?;
    let mut bytes = vec![0; usize::from(string.length)];
    copy_in(string.buffer, &mut bytes)?;
    from_utf16_bytes(&bytes)
}

#[derive(Debug)]
pub(crate) struct Name {
    pub(crate) root: Option<Arc<Object>>,
    pub(crate) path: String,
    pub(crate) attributes: u32,
}

impl Name {
    pub(crate) fn read(at: User<ObjectAttributes>) -> Result<Self, NtStatus> {
        let Some(at) = at.given() else {
            return Ok(Self {
                root: None,
                path: String::new(),
                attributes: 0,
            });
        };
        let given = at.read()?;
        if given.length as usize != size_of::<ObjectAttributes>() {
            return Err(NtStatus::INVALID_PARAMETER);
        }
        let path = match User::new(given.object_name).given() {
            Some(name) => read_text(name)?,
            None => String::new(),
        };
        let root = if given.root_directory == Handle::NULL {
            None
        } else {
            Some(Process::current().handles.get(given.root_directory)?)
        };
        Ok(Self {
            root,
            path,
            attributes: given.attributes,
        })
    }

    pub(crate) fn absolute(path: impl Into<String>) -> Self {
        Self {
            root: None,
            path: path.into(),
            attributes: 0,
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.path.is_empty()
    }

    pub(crate) fn is_inherited(&self) -> bool {
        self.attributes & ObjectAttributes::INHERIT != 0
    }

    pub(crate) fn is_made_by_part(&self) -> bool {
        self.root.is_none() && Parts::makes(&self.path)
    }

    fn is_permanent(&self) -> bool {
        self.attributes & ObjectAttributes::PERMANENT != 0
    }

    fn opens_existing(&self) -> bool {
        self.attributes & ObjectAttributes::OPEN_IF != 0
    }
}

#[derive(Debug)]
enum Entry {
    Permanent(Arc<Object>),
    Temporary(Weak<Object>),
}

impl Entry {
    fn object(&self) -> Option<Arc<Object>> {
        match self {
            Self::Permanent(object) => Some(object.clone()),
            Self::Temporary(object) => object
                .upgrade()
                .filter(|object| !matches!(&**object, Object::Port(port) if port.has_ended())),
        }
    }
}

#[derive(Debug)]
struct Known {
    name: String,
    entry: Entry,
}

type Entries = BTreeMap<String, Known>;

#[derive(Debug, Default)]
pub(crate) struct Directory {
    path: String,
    entries: Mutex<Entries>,
    shadow: Option<Arc<Object>>,
}

pub(crate) const PARTITION: &str = "Partition";
pub(crate) const SESSION: &str = "Session";

#[derive(Debug)]
pub(crate) struct Namespace {
    root: Arc<Object>,
    known_dlls: KnownDlls,
}

fn directory(object: &Arc<Object>) -> Result<&Directory, NtStatus> {
    match &**object {
        Object::Directory(directory) => Ok(directory),
        _ => Err(NtStatus::OBJECT_PATH_NOT_FOUND),
    }
}

impl Directory {
    pub(crate) fn holds_ports(&self) -> bool {
        self.path == "\\RPC Control"
    }

    pub(crate) fn new(path: String) -> Self {
        Self::over(None, path)
    }

    pub(crate) fn over(shadow: Option<Arc<Object>>, path: String) -> Self {
        Self {
            path,
            entries: Mutex::default(),
            shadow,
        }
    }

    pub(crate) fn list(&self) -> Vec<(Vec<u16>, Vec<u16>)> {
        self.entries
            .lock()
            .values()
            .filter_map(|known| {
                let kind = known.entry.object()?.kind_name();
                Some((
                    known.name.encode_utf16().collect(),
                    kind.encode_utf16().collect(),
                ))
            })
            .collect()
    }

    pub(crate) fn path(&self) -> &str {
        &self.path
    }

    fn child(&self, name: &str) -> Option<Arc<Object>> {
        self.entries.lock().get(&folded(name))?.entry.object()
    }

    fn reach(&self, name: &str) -> Option<Arc<Object>> {
        self.child(name)
            .or_else(|| directory(self.shadow.as_ref()?).ok()?.reach(name))
    }

    fn child_path(&self, name: &str) -> String {
        format!("{}\\{name}", self.path)
    }
}

const RESOURCE_CONDITIONS: [(&str, bool); 9] = [
    ("HighCommitCondition", false),
    ("HighMemoryCondition", true),
    ("HighNonPagedPoolCondition", true),
    ("HighPagedPoolCondition", true),
    ("LowCommitCondition", true),
    ("LowMemoryCondition", false),
    ("LowNonPagedPoolCondition", false),
    ("LowPagedPoolCondition", false),
    ("MaximumCommitCondition", false),
];

impl Namespace {
    pub(crate) fn new(build: u16) -> Result<Self, NtStatus> {
        let root = Arc::new(Object::Directory(Directory::default()));
        let namespace = Self {
            root,
            known_dlls: KnownDlls::default(),
        };
        for path in [
            "\\ArcName",
            "\\BaseNamedObjects",
            "\\BaseNamedObjects\\Restricted",
            "\\Callback",
            "\\Device",
            "\\Driver",
            "\\DriverStore",
            "\\DriverStore\\Nodes",
            "\\DriverStores",
            "\\FileSystem",
            "\\GLOBAL??",
            "\\KernelObjects",
            "\\KnownDlls",
            "\\KnownDlls32",
            "\\RPC Control",
            "\\Security",
            "\\Sessions",
            "\\Sessions\\1",
            "\\Sessions\\0",
            "\\Sessions\\0\\DosDevices",
            "\\Sessions\\1\\AppContainerNamedObjects",
            "\\Sessions\\BNOLINKS",
            "\\Sessions\\1\\BaseNamedObjects",
            "\\Sessions\\1\\Windows",
            "\\UMDFCommunicationPorts",
            "\\Windows",
        ] {
            namespace.add(path, |path| Object::Directory(Directory::new(path)));
        }
        for (path, target) in [
            ("\\??", "\\GLOBAL??"),
            ("\\DosDevices", "\\??"),
            ("\\KnownDlls\\KnownDllPath", "C:\\Windows\\System32"),
            ("\\KnownDlls32\\KnownDllPath", "C:\\Windows\\SysWOW64"),
            ("\\BaseNamedObjects\\Global", "\\BaseNamedObjects"),
            ("\\BaseNamedObjects\\Local", "\\BaseNamedObjects"),
            ("\\BaseNamedObjects\\Session", "\\Sessions\\BNOLINKS"),
            ("\\Sessions\\BNOLINKS\\0", "\\BaseNamedObjects"),
            ("\\Sessions\\BNOLINKS\\1", "\\Sessions\\1\\BaseNamedObjects"),
            ("\\SystemRoot", "C:\\Windows"),
            (
                "\\Sessions\\1\\BaseNamedObjects\\Global",
                "\\BaseNamedObjects",
            ),
            (
                "\\Sessions\\1\\BaseNamedObjects\\Local",
                "\\Sessions\\1\\BaseNamedObjects",
            ),
            (
                "\\Sessions\\1\\BaseNamedObjects\\Session",
                "\\Sessions\\BNOLINKS",
            ),
        ] {
            namespace.add(path, |_| Object::SymbolicLink(target.to_owned()));
        }
        let is_ready = Event::new(true, false);
        namespace.add("\\Security\\LSA_AUTHENTICATION_INITIALIZED", |_| {
            Object::Event(is_ready)
        });
        for (condition, is_met) in RESOURCE_CONDITIONS {
            let event = Event::new(true, is_met);
            namespace.add(&format!("\\KernelObjects\\{condition}"), |_| {
                Object::Event(event)
            });
        }
        namespace.add("\\KernelObjects\\MemoryPartition0", |_| {
            Object::Foreign(Foreign {
                kind: PARTITION,
                data: Arc::new(()),
            })
        });
        namespace.add(monitor::COMMAND_PORT, |_| monitor::port());
        namespace.add_port(stations::MANAGER_PORT, stations::answer);
        namespace.add(power::SERVICE_PORT, |_| power::service_port());
        namespace.add(power::COORDINATOR_PORT, |_| power::coordinator_port());
        for (directory, drivers) in BUILT_IN_DRIVERS {
            for driver in drivers {
                namespace.add(&format!("{directory}\\{driver}"), |_| {
                    Object::Foreign(Foreign {
                        kind: "Driver",
                        data: Arc::new(()),
                    })
                });
            }
        }
        for device in BUILT_IN_DEVICES {
            namespace.add(&format!("\\Device\\{device}"), |_| {
                Object::Foreign(Foreign {
                    kind: "Device",
                    data: Arc::new(()),
                })
            });
        }
        for session in [0, 1] {
            let shared = crate::csr::shared_section(session, build)?;
            let path = format!("{}\\SharedSection", crate::csr::directory(session));
            namespace.add(&path, |_| Object::Section(shared));
            namespace.add(&format!("\\KernelObjects\\Session{session}"), |_| {
                Object::Foreign(Foreign {
                    kind: SESSION,
                    data: Arc::new(()),
                })
            });
        }
        Ok(namespace)
    }

    pub(crate) fn add_port(&self, path: &str, answer: fn(&[u8]) -> Vec<u8>) {
        let keeper = Keeper {
            connected: || {},
            answer,
        };
        self.add(path, |_| Object::Port(Port::kept_by(keeper)));
    }

    pub(crate) fn link(&self, path: &str, targets: Vec<String>) {
        if !targets.is_empty() {
            self.add(path, |_| Object::SymbolicLink(targets.join("\0")));
        } else if let Ok((parent, name)) = self.parent(&Name::absolute(path))
            && let Ok(parent) = directory(&parent)
        {
            parent.entries.lock().remove(&folded(&name));
        }
    }

    fn add(&self, path: &str, object: impl FnOnce(String) -> Object) {
        self.enter(path, |path| Arc::new(object(path)));
    }

    pub(crate) fn add_permanent(&self, path: &str, object: Arc<Object>) {
        self.enter(path, |_| object);
    }

    fn enter(&self, path: &str, object: impl FnOnce(String) -> Arc<Object>) {
        if let Ok((parent, name)) = self.parent(&Name::absolute(path))
            && let Ok(parent) = directory(&parent)
        {
            let entry = Entry::Permanent(object(parent.child_path(&name)));
            parent
                .entries
                .lock()
                .insert(folded(&name), Known { name, entry });
        }
    }

    pub(crate) fn sections_in(&self, folders: &[&str]) -> Vec<(String, ObjectRef)> {
        let own =
            [0, 1].map(|session| format!("{}\\SharedSection", crate::csr::directory(session)));
        let mut sections = Vec::new();
        for folder in folders {
            let Ok(folder) = self.open(&Name::absolute(*folder)) else {
                continue;
            };
            let Ok(folder) = directory(&folder) else {
                continue;
            };
            for known in folder.entries.lock().values() {
                let path = folder.child_path(&known.name);
                if let Some(object) = known.entry.object()
                    && matches!(&*object, Object::Section(_))
                    && !own.contains(&path)
                {
                    sections.push((path, ObjectRef::from_object(object)));
                }
            }
        }
        sections
    }

    pub(crate) fn provide(&self, path: &str, object: Object) -> Result<(), NtStatus> {
        let (parent, name) = self.parent(&Name::absolute(path))?;
        if directory(&parent)?.child(&name).is_none() {
            self.add(path, |_| object);
            Session::current().parts.note_made();
        }
        Ok(())
    }

    fn parent(&self, name: &Name) -> Result<(Arc<Object>, String), NtStatus> {
        let mut at = match &name.root {
            Some(root) => root.clone(),
            None if name.path.starts_with('\\') => self.root.clone(),
            None => return Err(NtStatus::OBJECT_PATH_SYNTAX_BAD),
        };
        let mut rest = name.path.trim_start_matches('\\').to_owned();
        let mut links = 0;
        while let Some((first, after)) = rest.split_once('\\') {
            let folder = directory(&at).ok();
            let found = folder
                .and_then(|folder| folder.reach(first))
                .ok_or_else(|| {
                    tracing::debug!(first, rest, "no such directory of objects");
                    NtStatus::OBJECT_PATH_NOT_FOUND
                })?;
            let after = after.to_owned();
            if let Some(target) = found.link_target() {
                links += 1;
                if links > LINK_LIMIT {
                    return Err(NtStatus::OBJECT_PATH_INVALID);
                }
                rest = format!("{}\\{after}", target.trim_start_matches('\\'));
                at = self.root.clone();
            } else {
                rest = after;
                at = found;
            }
        }
        Ok((at, rest))
    }

    pub(crate) fn open(&self, name: &Name) -> Result<Arc<Object>, NtStatus> {
        if name.is_empty() {
            return name.root.clone().ok_or(NtStatus::OBJECT_PATH_SYNTAX_BAD);
        }
        let (parent, last) = self.parent(name)?;
        if last.is_empty() {
            return Ok(parent);
        }
        let folder = directory(&parent)?;
        let session = Session::current();
        let is_there = |path: &str| self.peek(path).is_some();
        if let Some(found) = folder.child(&last)
            && (session.parts.are_settled()
                || !session.parts.hides(&folder.child_path(&last), is_there))
        {
            return Ok(found);
        }
        if let Some(shadow) = &folder.shadow {
            return self.open(&Name {
                root: Some(shadow.clone()),
                path: last,
                attributes: name.attributes,
            });
        }
        let path = folder.child_path(&last);
        if let Some(image) = self.known_dlls.open(&path) {
            let contents = SectionContents::Image(image?);
            return Ok(Arc::new(Object::Section(Section::new(contents))));
        }
        session.parts.start_for(&path);
        let find = || {
            let found = folder.child(&last);
            found.filter(|_| !session.parts.hides(&path, is_there))
        };
        let found = session.parts.wait_for_personal(&path, find).or_else(find);
        if let Some(found) = found.or_else(|| session.demands.meet(&path, find)) {
            return Ok(found);
        }
        tracing::trace!(path, "no such object");
        Err(NtStatus::OBJECT_NAME_NOT_FOUND)
    }

    fn peek(&self, path: &str) -> Option<Arc<Object>> {
        let (parent, last) = self.parent(&Name::absolute(path)).ok()?;
        directory(&parent).ok()?.child(&last)
    }

    pub(crate) fn keep_all(&self, path: &str) -> Result<(), NtStatus> {
        let folder = self.open(&Name::absolute(path))?;
        for known in directory(&folder)?.entries.lock().values_mut() {
            if let Some(object) = known.entry.object() {
                known.entry = Entry::Permanent(object);
            }
        }
        Ok(())
    }

    fn at_entry(
        folder: &Directory,
        wanted: &Arc<Object>,
        action: &mut dyn FnMut(&Directory, &mut Entries, String),
    ) -> bool {
        let mut entries = folder.entries.lock();
        let mut folders = Vec::new();
        let mut found = None;
        for (key, known) in entries.iter() {
            match known.entry.object() {
                Some(object) if Arc::ptr_eq(&object, wanted) => found = Some(key.clone()),
                Some(object) if matches!(&*object, Object::Directory(_)) => folders.push(object),
                _ => {}
            }
        }
        if let Some(key) = found {
            action(folder, &mut entries, key);
            return true;
        }
        drop(entries);
        folders
            .iter()
            .filter_map(|folder| directory(folder).ok())
            .any(|folder| Self::at_entry(folder, wanted, action))
    }

    pub(crate) fn path_of(&self, object: &Arc<Object>) -> Option<String> {
        let mut path = None;
        Self::at_entry(
            directory(&self.root).ok()?,
            object,
            &mut |folder, entries, key| {
                path = entries
                    .get(&key)
                    .map(|known| folder.child_path(&known.name));
            },
        );
        path
    }

    pub(crate) fn set_permanent(&self, object: &Arc<Object>, is_permanent: bool) {
        let Ok(root) = directory(&self.root) else {
            return;
        };
        Self::at_entry(root, object, &mut |_, entries, key| {
            if let Some(known) = entries.get_mut(&key) {
                known.entry = if is_permanent {
                    Entry::Permanent(object.clone())
                } else {
                    Entry::Temporary(Arc::downgrade(object))
                };
            }
        });
    }

    pub(crate) fn remove(&self, object: &Arc<Object>) {
        if let Ok(root) = directory(&self.root) {
            Self::at_entry(root, object, &mut |_, entries, key| {
                entries.remove(&key);
            });
        }
    }

    pub(crate) fn create(
        &self,
        name: &Name,
        object: impl FnOnce(String) -> Result<Object, NtStatus>,
    ) -> Result<(Arc<Object>, bool), NtStatus> {
        if name.is_empty() {
            return object(String::new()).map(|object| (Arc::new(object), true));
        }
        let (parent, last) = self.parent(name)?;
        let folder = directory(&parent)?;
        let mut entries = folder.entries.lock();
        if let Some(found) = entries
            .get(&folded(&last))
            .and_then(|known| known.entry.object())
        {
            return if name.opens_existing() {
                Ok((found, false))
            } else {
                Err(NtStatus::OBJECT_NAME_COLLISION)
            };
        }
        let path = folder.child_path(&last);
        tracing::trace!(path, "naming object");
        Session::current().parts.start_for(&path);
        let created = Arc::new(object(path)?);
        entries.retain(|_, known| known.entry.object().is_some());
        let entry = if name.is_permanent() {
            Entry::Permanent(created.clone())
        } else {
            Entry::Temporary(Arc::downgrade(&created))
        };
        entries.insert(folded(&last), Known { name: last, entry });
        drop(entries);
        Session::current().parts.note_made();
        Ok((created, true))
    }
}
