use std::env;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug)]
pub struct Shipped {
    pub variable: &'static str,
    pub installed: &'static str,
}

impl Shipped {
    #[must_use]
    pub fn find(&self, file: &str) -> Option<PathBuf> {
        self.folders()
            .map(|folder| folder.join(file))
            .find(|path| path.is_file())
    }

    #[must_use]
    pub fn folder(&self) -> Option<PathBuf> {
        self.folders().find(|folder| folder.is_dir())
    }

    fn folders(&self) -> impl Iterator<Item = PathBuf> {
        let named = env::var_os(self.variable)
            .map(|paths| env::split_paths(&paths).collect::<Vec<_>>())
            .unwrap_or_default();
        let beside = env::current_exe()
            .ok()
            .and_then(|program| Some(install_root(&program)?.join(self.installed)));
        named.into_iter().chain(beside)
    }
}

#[cfg(unix)]
fn install_root(program: &Path) -> Option<&Path> {
    program.parent()?.parent()
}

#[cfg(windows)]
fn install_root(program: &Path) -> Option<&Path> {
    program.parent()
}
