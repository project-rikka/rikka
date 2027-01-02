use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use rikka_dirs::Paths;
use rikka_file_format::JsonFormat;
use rustix::fs::{FlockOperation, flock};

use crate::bases::{Base, Bases, Manifest, remove_tree};
use crate::config::{Config, ProgramOrigin};
use crate::error::{At, Error, Result};
use crate::installation::Installation;

const FORMAT: JsonFormat = JsonFormat::new("rikka-windows");
const CONFIG: &str = "windows.json";
const LOCK: &str = "windows.lock";
const REFRESH_LOCK: &str = "refresh.lock";
const FOLDER: &str = "windows";
pub(crate) const DRIVE: &str = "drive_c";
const BASES: &str = "bases";
const SHARED_BASES: &str = "/var/lib/rikka/windows";

/// Where the session of a person's programs has its socket.
#[must_use]
pub fn session_folder(paths: &Paths) -> PathBuf {
    let transient = paths.runtime_dir().unwrap_or(paths.cache_dir());
    transient.join("nt").join("person")
}

/// Where a person has their Windows: drive C: and what they chose for it.
#[derive(Clone, Debug)]
pub struct Home {
    folder: PathBuf,
    bases: Vec<Bases>,
}

impl Home {
    /// The one in a folder, which starts from the best Windows in `bases`.
    pub fn new(folder: impl Into<PathBuf>, bases: impl IntoIterator<Item = Bases>) -> Self {
        Self {
            folder: folder.into(),
            bases: bases.into_iter().collect(),
        }
    }

    /// That of the person who runs this.
    pub fn of_person(paths: &Paths) -> Self {
        let folder = paths.data_dir().join(FOLDER);
        let own = Bases::new(folder.join(BASES));
        Self::new(folder, [Bases::shared(), own])
    }

    /// Changes whenever something in [`Config`] does.
    #[must_use]
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The folder with what is different on drive C:.
    #[must_use]
    pub fn drive_folder(&self) -> PathBuf {
        self.folder.join(DRIVE)
    }

    /// Where installed Windows are looked for.
    #[must_use]
    pub fn bases(&self) -> &[Bases] {
        &self.bases
    }

    /// Where the person can install one without asking anybody.
    #[must_use]
    pub fn own_bases(&self) -> Bases {
        Bases::new(self.folder.join(BASES))
    }

    /// The Windows a new drive C: starts from.
    #[must_use]
    pub fn newest_base(&self) -> Option<Base> {
        let bases = self.bases.iter().flat_map(Bases::list);
        bases.reduce(|best, base| {
            let version = |base: &Base| {
                let Manifest {
                    build, revision, ..
                } = base.manifest;
                (build, revision, base.is_complete())
            };
            if version(&base) > version(&best) {
                base
            } else {
                best
            }
        })
    }

    /// The Windows of drive C:, should it lack files that installing it again
    /// adds.
    pub fn incomplete_base(&self) -> Result<Option<Base>> {
        if self.newest_base().is_some_and(|base| base.is_complete()) {
            return Ok(None);
        }
        Ok(self.read()?.base.filter(|base| !base.is_complete()))
    }

    fn config(&self) -> Result<Config> {
        match FORMAT.load(self.folder.join(CONFIG)) {
            Err(rikka_file_format::Error::Read { source, .. })
                if source.kind() == io::ErrorKind::NotFound =>
            {
                Ok(Config::default())
            }
            config => Ok(config?),
        }
    }

    /// What is there now.
    pub fn read(&self) -> Result<Installation> {
        let config = self.config()?;
        let known = config.base.as_deref().and_then(|id| {
            let found = self.bases.iter().filter_map(|bases| bases.get(id).ok());
            found.reduce(
                |best, base| match (best.is_complete(), base.is_complete()) {
                    (false, true) => base,
                    _ => best,
                },
            )
        });
        Ok(Installation {
            base: known.or_else(|| self.newest_base()),
            folder: self.folder.clone(),
            config,
        })
    }

    /// Changes what is known of it, alone among all processes.
    pub fn update(&self, change: impl FnOnce(&mut Config)) -> Result<Installation> {
        let _alone = self.lock(LOCK)?;
        let before = self.config()?;
        let mut config = before.clone();
        change(&mut config);
        if config != before {
            FORMAT.save(self.folder.join(CONFIG), &config)?;
        }
        self.read()
    }

    /// Makes drive C: unless there is one.
    pub fn begin(&self) -> Result<Installation> {
        let base = self.read()?.base.ok_or(Error::NotInstalled)?;
        let installation = self.update(|config| config.base = Some(base.id))?;
        let drive = installation.drive_folder();
        fs::create_dir_all(&drive).at(&drive)?;
        Ok(installation)
    }

    pub fn remove_program(&self, program: &str) -> Result<Installation> {
        let installation = self.update(|config| {
            config.programs.retain(|known| known.id != program);
        })?;
        let icon = installation.icon(program);
        match fs::remove_file(&icon) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error).at(&icon),
            _ => Ok(installation),
        }
    }

    /// Makes drive C: as it was when it was new. What the person chose stays,
    /// as do the programs they added from elsewhere.
    pub fn reset(&self) -> Result<Installation> {
        let installation = self.read()?;
        if installation.is_running() {
            return Err(Error::Running);
        }
        for folder in [
            installation.drive_folder(),
            installation.removed(),
            installation.icons(),
        ] {
            if folder.exists() {
                let doomed = self.folder.join(".reset");
                if doomed.exists() {
                    remove_tree(&doomed)?;
                }
                fs::rename(&folder, &doomed).at(&folder)?;
                remove_tree(&doomed)?;
            }
        }
        self.update(|config| {
            config.base = None;
            config.is_ready = false;
            config.has_runtimes = false;
            config.startup.clear();
            config.programs.retain(|program| {
                program.origin == ProgramOrigin::Added && !program.target.as_str().starts_with("C:")
            });
        })?;
        self.begin()
    }

    /// Waits until no other process compares the list of programs with their
    /// shortcuts, and keeps others from it for as long as the file is open.
    pub fn lock_refresh(&self) -> Result<File> {
        self.lock(REFRESH_LOCK)
    }

    fn lock(&self, name: &str) -> Result<File> {
        fs::create_dir_all(&self.folder).at(&self.folder)?;
        let path = self.folder.join(name);
        let file = File::create(&path).at(&path)?;
        flock(&file, FlockOperation::LockExclusive)
            .map_err(io::Error::from)
            .at(&path)?;
        Ok(file)
    }
}

impl Bases {
    /// Those all people of the machine share.
    #[must_use]
    pub fn shared() -> Self {
        Self::new(SHARED_BASES)
    }
}
