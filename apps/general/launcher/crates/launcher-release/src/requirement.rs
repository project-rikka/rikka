use std::fmt;
use std::path::PathBuf;

use launcher_install::{JavaChoice, JavaSupply};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Requirement {
    Glibc {
        version: String,
    },
    Library {
        soname: String,
    },
    Java {
        major: u32,
    },
    #[serde(other)]
    Unknown,
}

impl fmt::Display for Requirement {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Requirement::Glibc { version } => write!(formatter, "glibc {version}"),
            Requirement::Library { soname } => formatter.write_str(soname),
            Requirement::Java { major } => write!(formatter, "Java {major}"),
            Requirement::Unknown => formatter.write_str("a newer launcher"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Host {
    pub glibc: Option<String>,
    pub libraries: Option<PathBuf>,
    pub java: JavaSupply,
}

impl Host {
    #[must_use]
    pub fn current(java: &JavaChoice) -> Host {
        Host {
            glibc: glibc_version(),
            libraries: launcher_install::native_libraries(),
            java: launcher_install::java_supply(java),
        }
    }

    #[must_use]
    pub fn satisfies(&self, requirement: &Requirement) -> bool {
        match requirement {
            Requirement::Glibc { version } => match (&self.glibc, numbers(version)) {
                (Some(installed), Some(required)) => {
                    numbers(installed).is_some_and(|installed| installed >= required)
                }
                _ => false,
            },
            Requirement::Library { soname } => {
                let plain = !soname.is_empty() && !soname.contains(['/', '\\']);
                plain
                    && self
                        .libraries
                        .as_ref()
                        .is_some_and(|libraries| libraries.join(soname).exists())
            }
            Requirement::Java { major } => match self.java {
                JavaSupply::Downloaded => true,
                JavaSupply::Installed(installed) => installed >= *major,
                JavaSupply::Missing => false,
            },
            Requirement::Unknown => false,
        }
    }

    #[must_use]
    pub fn unmet(&self, requires: &[Requirement]) -> Vec<Requirement> {
        requires
            .iter()
            .filter(|requirement| !self.satisfies(requirement))
            .cloned()
            .collect()
    }

    #[must_use]
    pub fn meets(&self, requires: &[Requirement]) -> bool {
        requires
            .iter()
            .all(|requirement| self.satisfies(requirement))
    }
}

fn numbers(version: &str) -> Option<Vec<u32>> {
    version.split('.').map(|part| part.parse().ok()).collect()
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn glibc_version() -> Option<String> {
    let version = unsafe { std::ffi::CStr::from_ptr(libc::gnu_get_libc_version()) };
    version.to_str().ok().map(str::to_owned)
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
fn glibc_version() -> Option<String> {
    None
}
