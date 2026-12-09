use std::path::Path;

use rikka_types::CancelToken;

use crate::error::Result;
use crate::importer::ImportCtx;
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
        self.extensions
            .iter()
            .any(|known| known.eq_ignore_ascii_case(extension))
    }
}

pub trait Container: Send + Sync + 'static {
    fn info(&self) -> ContainerInfo;

    fn members(&self, path: &Path, cancel: &CancelToken) -> Result<Vec<String>>;

    fn read(
        &self,
        path: &Path,
        member: &str,
        registry: &Registry,
        ctx: &mut ImportCtx<'_>,
    ) -> Result<Model>;
}
