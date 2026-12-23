use std::path::Path;

use rikka_types::CancelToken;

use crate::error::{Error, Result};
use crate::importer::{Confidence, ImportCtx};
use crate::model::Model;
use crate::registry::Registry;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContainerInfo {
    pub name: &'static str,
    pub extensions: &'static [&'static str],
}

impl ContainerInfo {
    #[must_use]
    pub fn holds_extension(&self, extension: &str) -> bool {
        crate::path::lists_extension(self.extensions, extension)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub name: String,
    pub label: String,
}

impl Member {
    pub fn new(name: impl Into<String>) -> Self {
        let name = name.into();
        Self {
            label: crate::path::file_name(&name).to_owned(),
            name,
        }
    }

    #[must_use]
    pub fn labelled(self, label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            ..self
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Members {
    entries: Vec<Member>,
    preferred: Option<usize>,
}

impl Members {
    #[must_use]
    pub fn new(entries: impl IntoIterator<Item = Member>) -> Self {
        Self {
            entries: entries.into_iter().collect(),
            preferred: None,
        }
    }

    #[must_use]
    pub fn preferring(self, name: &str) -> Self {
        Self {
            preferred: self.entries.iter().position(|member| member.name == name),
            ..self
        }
    }

    #[must_use]
    pub fn entries(&self) -> &[Member] {
        &self.entries
    }

    #[must_use]
    pub fn preferred(&self) -> Option<usize> {
        self.preferred
    }

    pub(crate) fn opened(self) -> Result<Member> {
        let count = self.entries.len();
        let chosen = match (count, self.preferred) {
            (0, _) => return Err(Error::NoMember),
            (_, Some(preferred)) => preferred,
            (1, None) => 0,
            (_, None) => return Err(Error::AmbiguousMember { members: count }),
        };
        self.entries.into_iter().nth(chosen).ok_or(Error::NoMember)
    }
}

pub trait Container: Send + Sync + 'static {
    fn info(&self) -> ContainerInfo;

    fn sniff(&self, head: &[u8]) -> Confidence {
        let _ = head;
        Confidence::No
    }

    fn members(&self, path: &Path, cancel: &CancelToken) -> Result<Members>;

    fn read(
        &self,
        path: &Path,
        member: &str,
        registry: &Registry,
        ctx: &mut ImportCtx<'_>,
    ) -> Result<Model>;
}
