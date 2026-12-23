use std::ffi::OsString;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ModelFile {
    path: PathBuf,
    member: Option<String>,
}

impl ModelFile {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            member: None,
        }
    }

    pub fn from_parts(path: impl Into<PathBuf>, member: Option<impl Into<String>>) -> Self {
        Self {
            path: path.into(),
            member: member.map(Into::into),
        }
    }

    #[must_use]
    pub fn with_member(self, member: impl Into<String>) -> Self {
        Self {
            member: Some(member.into()),
            ..self
        }
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    #[must_use]
    pub fn member(&self) -> Option<&str> {
        self.member.as_deref()
    }

    #[must_use]
    pub fn file_name(&self) -> String {
        match &self.member {
            Some(member) => crate::path::file_name(member).to_owned(),
            None => self
                .path
                .file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned()),
        }
    }

    #[must_use]
    pub fn stem(&self) -> String {
        crate::path::stem(&self.file_name()).to_owned()
    }

    #[must_use]
    pub fn sibling_path(&self) -> PathBuf {
        match &self.member {
            Some(member) => {
                let mut name = self
                    .path
                    .file_name()
                    .map_or_else(OsString::new, ToOwned::to_owned);
                name.push(".");
                name.push(crate::path::file_name(member));
                self.path.with_file_name(name)
            }
            None => self.path.clone(),
        }
    }
}

impl From<PathBuf> for ModelFile {
    fn from(path: PathBuf) -> Self {
        Self::new(path)
    }
}

impl From<&Path> for ModelFile {
    fn from(path: &Path) -> Self {
        Self::new(path)
    }
}
