use std::fmt::Debug;
use std::hash::Hash;
use std::path::{Path, PathBuf};

pub trait Address: Clone + Debug + Eq + Hash + Send + Sync + 'static {
    #[must_use]
    fn child(&self, name: &str) -> Self;

    /// The place inside `folder` with the very name this one has, also when it is not Unicode.
    #[must_use]
    fn moved_into(&self, folder: &Self) -> Self;

    fn parent(&self) -> Option<Self>;

    fn contains(&self, other: &Self) -> bool;

    fn name(&self) -> String;
}

impl Address for PathBuf {
    fn child(&self, name: &str) -> Self {
        self.join(name)
    }

    fn moved_into(&self, folder: &Self) -> Self {
        folder.join(self.file_name().unwrap_or_default())
    }

    fn parent(&self) -> Option<Self> {
        Path::parent(self).map(Path::to_path_buf)
    }

    fn contains(&self, other: &Self) -> bool {
        other.starts_with(self)
    }

    fn name(&self) -> String {
        self.file_name().map_or_else(
            || self.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        )
    }
}
