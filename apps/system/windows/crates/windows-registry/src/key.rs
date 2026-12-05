use std::fmt;

use crate::error::{Error, Result};

pub const CURRENT_USER_SID: &str = "S-1-5-21-0-0-0-1000";

const MACHINE: &str = "Machine";

const USER: &str = "User";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RootKey {
    ClassesRoot,
    CurrentUser,
    LocalMachine,
    Users,
    CurrentConfig,
    DynData,
}

impl RootKey {
    pub const ALL: [RootKey; 6] = [
        RootKey::LocalMachine,
        RootKey::Users,
        RootKey::ClassesRoot,
        RootKey::CurrentConfig,
        RootKey::CurrentUser,
        RootKey::DynData,
    ];

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            RootKey::ClassesRoot => "HKEY_CLASSES_ROOT",
            RootKey::CurrentUser => "HKEY_CURRENT_USER",
            RootKey::LocalMachine => "HKEY_LOCAL_MACHINE",
            RootKey::Users => "HKEY_USERS",
            RootKey::CurrentConfig => "HKEY_CURRENT_CONFIG",
            RootKey::DynData => "HKEY_DYN_DATA",
        }
    }

    #[must_use]
    pub fn abbreviation(self) -> &'static str {
        match self {
            RootKey::ClassesRoot => "HKCR",
            RootKey::CurrentUser => "HKCU",
            RootKey::LocalMachine => "HKLM",
            RootKey::Users => "HKU",
            RootKey::CurrentConfig => "HKCC",
            RootKey::DynData => "HKDD",
        }
    }

    #[must_use]
    pub fn from_name(name: &str) -> Option<RootKey> {
        RootKey::ALL.into_iter().find(|root| {
            name.eq_ignore_ascii_case(root.name()) || name.eq_ignore_ascii_case(root.abbreviation())
        })
    }

    fn absolute(self) -> &'static [&'static str] {
        match self {
            RootKey::ClassesRoot => &[MACHINE, "Software", "Classes"],
            RootKey::CurrentUser => &[USER, CURRENT_USER_SID],
            RootKey::LocalMachine => &[MACHINE],
            RootKey::Users => &[USER],
            RootKey::CurrentConfig => &[
                MACHINE,
                "System",
                "CurrentControlSet",
                "Hardware Profiles",
                "Current",
            ],
            RootKey::DynData => &["DynData"],
        }
    }
}

impl fmt::Display for RootKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct KeyPath {
    root: RootKey,
    path: String,
}

impl KeyPath {
    #[must_use]
    pub fn new(root: RootKey, path: &str) -> KeyPath {
        KeyPath {
            root,
            path: components(path).join("\\"),
        }
    }

    pub fn parse(text: &str) -> Result<KeyPath> {
        let (root, path) = text.split_once('\\').unwrap_or((text, ""));
        let root =
            RootKey::from_name(root).ok_or_else(|| Error::UnknownRootKey(root.to_owned()))?;
        Ok(KeyPath::new(root, path))
    }

    #[must_use]
    pub fn root(&self) -> RootKey {
        self.root
    }

    #[must_use]
    pub fn path(&self) -> &str {
        &self.path
    }

    #[must_use]
    pub fn is_root(&self) -> bool {
        self.path.is_empty()
    }

    #[must_use]
    pub fn join(&self, child: &str) -> KeyPath {
        KeyPath::new(self.root, &format!("{}\\{child}", self.path))
    }

    pub(crate) fn absolute(&self) -> Vec<String> {
        self.root
            .absolute()
            .iter()
            .copied()
            .chain(components(&self.path))
            .map(str::to_owned)
            .collect()
    }
}

impl fmt::Display for KeyPath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.root.name())?;
        if !self.path.is_empty() {
            write!(formatter, "\\{}", self.path)?;
        }
        Ok(())
    }
}

pub(crate) fn components(path: &str) -> Vec<&str> {
    path.split('\\')
        .filter(|component| !component.is_empty())
        .collect()
}

pub(crate) fn owned_components(path: &str) -> Vec<String> {
    components(path).into_iter().map(str::to_owned).collect()
}
