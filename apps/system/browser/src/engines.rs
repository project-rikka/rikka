use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

use rikka_web::{Profile, Runtime, RuntimeBuilder};

use browser_model::ProfileId;

const PROFILES: &str = "browser/profiles";

#[derive(Debug, Default)]
pub(crate) struct Engines {
    started: HashMap<ProfileId, Runtime>,
}

impl Engines {
    pub(crate) fn running(&self, profile: ProfileId) -> Option<Runtime> {
        self.started
            .get(&profile)
            .filter(|runtime| runtime.is_running())
            .cloned()
    }

    pub(crate) fn start(
        &mut self,
        profile: ProfileId,
        prepare: impl FnOnce(RuntimeBuilder) -> RuntimeBuilder,
    ) -> rikka_web::Result<Runtime> {
        let builder = Runtime::builder().profile(Profile::Persistent(folder(profile)?));
        let runtime = prepare(builder).start()?;
        self.started.insert(profile, runtime.clone());
        Ok(runtime)
    }

    pub(crate) fn alive(&self) -> Vec<(ProfileId, Runtime)> {
        self.started
            .iter()
            .filter(|(_, runtime)| runtime.is_running())
            .map(|(profile, runtime)| (*profile, runtime.clone()))
            .collect()
    }

    pub(crate) fn forget(&mut self, profile: ProfileId) {
        self.started.remove(&profile);
    }
}

fn profile(base: &Path, id: ProfileId) -> PathBuf {
    base.join(PROFILES).join(id.get().to_string())
}

pub(crate) fn folders(id: ProfileId) -> Vec<PathBuf> {
    let Ok(paths) = rikka_dirs::Paths::resolve() else {
        return Vec::new();
    };
    [paths.data_dir(), paths.cache_dir()]
        .into_iter()
        .map(|base| profile(base, id))
        .collect()
}

fn folder(id: ProfileId) -> rikka_web::Result<PathBuf> {
    let paths = rikka_dirs::Paths::resolve().map_err(|error| rikka_web::Error::Profile {
        path: PathBuf::from(PROFILES),
        source: io::Error::new(io::ErrorKind::NotFound, error),
    })?;
    Ok(profile(paths.data_dir(), id))
}
