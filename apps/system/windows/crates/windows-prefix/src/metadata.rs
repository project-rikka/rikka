use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;

use jiff::Timestamp;
use rikka_file_format::JsonFormat;
use serde::{Deserialize, Serialize};

use crate::error::Error;

pub(crate) const FORMAT: JsonFormat = JsonFormat::new("rikka-windows-prefix");

const SYSTEM_DRIVE: char = 'c';

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Metadata {
    pub name: String,
    #[serde(with = "timestamp")]
    pub created: Timestamp,
    pub runner: Option<String>,
    pub grants: Vec<Grant>,
    pub settings: WindowsSettings,
}

impl Metadata {
    pub(crate) fn new(name: String, created: Timestamp) -> Metadata {
        Metadata {
            name,
            created,
            runner: None,
            grants: Vec::new(),
            settings: WindowsSettings::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grant {
    pub host_path: PathBuf,
    pub access: Access,
    pub target: GrantTarget,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Access {
    ReadOnly,
    ReadWrite,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GrantTarget {
    Drive(DriveLetter),
    UserFolder(UserFolder),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "char", into = "char")]
pub struct DriveLetter(char);

impl DriveLetter {
    pub fn new(letter: char) -> Result<DriveLetter, Error> {
        let lower = letter.to_ascii_lowercase();
        if lower.is_ascii_lowercase() && lower != SYSTEM_DRIVE {
            Ok(DriveLetter(lower))
        } else {
            Err(Error::InvalidDriveLetter(letter))
        }
    }

    #[must_use]
    pub fn as_char(self) -> char {
        self.0
    }

    pub(crate) fn device_name(self) -> String {
        format!("{}:", self.0)
    }
}

impl TryFrom<char> for DriveLetter {
    type Error = Error;

    fn try_from(letter: char) -> Result<DriveLetter, Error> {
        DriveLetter::new(letter)
    }
}

impl From<DriveLetter> for char {
    fn from(letter: DriveLetter) -> char {
        letter.0
    }
}

impl fmt::Display for DriveLetter {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}:", self.0.to_ascii_uppercase())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UserFolder {
    AppData,
    Desktop,
    Documents,
    Downloads,
    Music,
    Pictures,
    Videos,
    Templates,
}

impl UserFolder {
    pub const ALL: [UserFolder; 8] = [
        UserFolder::AppData,
        UserFolder::Desktop,
        UserFolder::Documents,
        UserFolder::Downloads,
        UserFolder::Music,
        UserFolder::Pictures,
        UserFolder::Videos,
        UserFolder::Templates,
    ];

    #[must_use]
    pub fn relative_path(self) -> &'static str {
        match self {
            UserFolder::AppData => "AppData",
            UserFolder::Desktop => "Desktop",
            UserFolder::Documents => "Documents",
            UserFolder::Downloads => "Downloads",
            UserFolder::Music => "Music",
            UserFolder::Pictures => "Pictures",
            UserFolder::Videos => "Videos",
            UserFolder::Templates => "AppData/Roaming/Microsoft/Windows/Templates",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowsSettings {
    pub version: Option<WindowsVersion>,
    pub dll_overrides: BTreeMap<String, DllMode>,
    pub dpi: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WindowsVersion {
    #[serde(rename = "win10")]
    Windows10,
    #[serde(rename = "win11")]
    Windows11,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DllMode {
    Native,
    Builtin,
    NativeBuiltin,
    BuiltinNative,
    Disabled,
}

impl DllMode {
    #[must_use]
    pub fn as_registry_str(self) -> &'static str {
        match self {
            DllMode::Native => "native",
            DllMode::Builtin => "builtin",
            DllMode::NativeBuiltin => "native,builtin",
            DllMode::BuiltinNative => "builtin,native",
            DllMode::Disabled => "",
        }
    }
}

mod timestamp {
    use jiff::Timestamp;
    use serde::de::Error as _;
    use serde::{Deserialize, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(
        time: &Timestamp,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.collect_str(time)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Timestamp, D::Error> {
        String::deserialize(deserializer)?
            .parse()
            .map_err(D::Error::custom)
    }
}
