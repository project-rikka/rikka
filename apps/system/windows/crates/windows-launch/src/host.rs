use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use rikka_shipped::Shipped;

use crate::error::{Error, Result};

const HOST: Shipped = Shipped {
    variable: "RIKKA_WINDOWS_HOST_PATH",
    installed: "lib/rikka-windows-host",
};

const WRAPPER: &str = "bin/rikka-windows-host";

const GAMESCOPE: &str = "gamescope";

const MANGOAPP: &str = "mangoapp";

const SECURITY_WRAPPERS: &str = "/run/wrappers/bin";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Host {
    wrapper: PathBuf,
    gamescope: Option<PathBuf>,
    mangoapp: Option<PathBuf>,
}

impl Host {
    pub fn locate() -> Result<Host> {
        let wrapper = HOST.find(WRAPPER).ok_or(Error::HostMissing)?;
        let search = std::env::var_os("PATH").unwrap_or_default();
        let gamescope = std::iter::once(PathBuf::from(SECURITY_WRAPPERS))
            .chain(std::env::split_paths(&search))
            .map(|folder| folder.join(GAMESCOPE))
            .find(|path| is_executable(path));
        let mangoapp = find_in(&search, MANGOAPP);
        Ok(Host {
            wrapper,
            gamescope,
            mangoapp,
        })
    }

    #[must_use]
    pub fn new(wrapper: impl Into<PathBuf>) -> Host {
        Host {
            wrapper: wrapper.into(),
            gamescope: None,
            mangoapp: None,
        }
    }

    #[must_use]
    pub fn with_gamescope(mut self, gamescope: impl Into<PathBuf>) -> Host {
        self.gamescope = Some(gamescope.into());
        self
    }

    #[must_use]
    pub fn with_mangoapp(mut self, mangoapp: impl Into<PathBuf>) -> Host {
        self.mangoapp = Some(mangoapp.into());
        self
    }

    #[must_use]
    pub fn wrapper(&self) -> &Path {
        &self.wrapper
    }

    #[must_use]
    pub fn gamescope(&self) -> Option<&Path> {
        self.gamescope.as_deref()
    }

    #[must_use]
    pub fn mangoapp(&self) -> Option<&Path> {
        self.mangoapp.as_deref()
    }
}

fn find_in(search: &OsStr, name: &str) -> Option<PathBuf> {
    std::env::split_paths(search)
        .map(|folder| folder.join(name))
        .find(|path| is_executable(path))
}

fn is_executable(path: &Path) -> bool {
    rustix::fs::access(path, rustix::fs::Access::EXEC_OK).is_ok() && path.is_file()
}
