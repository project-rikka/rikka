use std::ffi::OsString;
use std::io;
use std::os::fd::AsFd;
use std::path::{Path, PathBuf};

use crate::Result;
use crate::drives::SYSTEM_LETTER;
use crate::session::SharedFolder;
use crate::session::{self, Place, Request};
use crate::subsystem::{HostFile, Library, RegistryValue, Subsystem};
use crate::terminal::Keeper;
use crate::volume::Volume;
use rikka_nt_layers::Foundation;

/// A Windows program about to run.
#[derive(Debug)]
#[must_use]
pub struct Launch {
    place: Place,
    program: PathBuf,
    arguments: Vec<OsString>,
    is_alone: bool,
    with_children: bool,
    has_window: bool,
}

fn program_at(system: &Volume, program: &Path) -> io::Result<PathBuf> {
    let text = program.to_string_lossy();
    if let Some((drive, path)) = text.split_once(':')
        && let [drive] = drive.as_bytes()
        && (path.starts_with(['\\', '/']))
    {
        let is_own = drive.eq_ignore_ascii_case(&(SYSTEM_LETTER as u8));
        let path = path.replace('/', "\\");
        return Ok(if is_own {
            system.resolve(&path)
        } else {
            Volume::new("/").resolve(&path)
        });
    }
    let exact = std::path::absolute(program)?;
    if exact.exists() {
        return Ok(system.layers().known_as(exact));
    }
    let found = Volume::new("/").resolve(&exact.to_string_lossy().replace('/', "\\"));
    if found.exists() || text.contains('/') {
        return Ok(found);
    }
    let candidates = ["System32\\", ""].map(|folder| format!("Windows\\{folder}{text}"));
    let candidates = candidates
        .iter()
        .flat_map(|path| [path.clone(), format!("{path}.exe")])
        .map(|path| system.resolve(&path));
    Ok(candidates
        .into_iter()
        .find(|path| system.layers().actual(path).is_file())
        .unwrap_or(exact))
}

impl Launch {
    /// Runs `program` with the Windows files under `root`, the folder drive C:
    /// stands for. The program is a path of Linux or of Windows, or the name of
    /// one that comes with Windows; its case does not matter. Laid out images are kept in `cache`, and what finds a
    /// running session in `runtime`.
    pub fn new(
        root: impl Into<PathBuf>,
        cache: impl Into<PathBuf>,
        runtime: impl Into<PathBuf>,
        program: impl AsRef<Path>,
    ) -> Self {
        let root = root.into();
        Self {
            program: program.as_ref().to_owned(),
            place: Place {
                root,
                base: None,
                cache: cache.into(),
                runtime: runtime.into(),
                libraries: Vec::new(),
                library_folder: PathBuf::new(),
                files: Vec::new(),
                values: Vec::new(),
                folders: Vec::new(),
                driver_kernel: None,
            },
            arguments: Vec::new(),
            is_alone: false,
            with_children: false,
            has_window: false,
        }
    }

    /// Has drive C: start as an installed Windows, and `root` hold only what is
    /// different.
    pub fn on(mut self, base: Foundation) -> Self {
        self.place.base = Some(base);
        self
    }

    pub fn arguments(mut self, arguments: impl IntoIterator<Item = OsString>) -> Self {
        self.arguments.extend(arguments);
        self
    }

    /// Has programs find `libraries`, kept in `folder`, in place of those of
    /// Windows.
    pub fn libraries(
        mut self,
        libraries: impl IntoIterator<Item = Library>,
        folder: impl Into<PathBuf>,
    ) -> Self {
        self.place.libraries.extend(libraries);
        self.place.library_folder = folder.into();
        self
    }

    /// Has programs find files of the host on drive C:, where nothing is
    /// written.
    pub fn host_files(mut self, files: impl IntoIterator<Item = HostFile>) -> Self {
        self.place.files.extend(files);
        self
    }

    /// Has drivers of Windows run on the kernel of a file, in a virtual machine
    /// that starts with the first of them. Without it none is loaded.
    pub fn driver_kernel(mut self, file: Option<PathBuf>) -> Self {
        self.place.driver_kernel = file;
        self
    }

    /// Adds to what the registry says of the machine.
    pub fn values(mut self, values: impl IntoIterator<Item = RegistryValue>) -> Self {
        self.place.values.extend(values);
        self
    }

    /// Has the person's folder in Windows lead to folders of the host.
    pub fn shared_folders(mut self, folders: impl IntoIterator<Item = SharedFolder>) -> Self {
        self.place.folders.extend(folders);
        self
    }

    /// Gives the program a session of its own instead of the one all share.
    pub fn alone(mut self, is_alone: bool) -> Self {
        self.is_alone = is_alone;
        self
    }

    /// Waits for all processes the program starts as well.
    pub fn with_children(mut self, with_children: bool) -> Self {
        self.with_children = with_children;
        self
    }

    /// Shows the console of a program that writes to one in a window, instead of
    /// passing on what it writes.
    pub fn in_window(mut self, has_window: bool) -> Self {
        self.has_window = has_window;
        self
    }

    /// Runs the program and returns its exit status. `subsystem` answers the
    /// system calls of windows and graphics in a session that starts for it.
    pub fn run<S: Subsystem>(self, subsystem: impl Fn() -> S) -> Result<u32> {
        let streams = [
            io::stdin().as_fd().try_clone_to_owned()?,
            io::stdout().as_fd().try_clone_to_owned()?,
            io::stderr().as_fd().try_clone_to_owned()?,
        ];
        let (_keeper, resizes) = Keeper::start()?.unzip();
        let volume = Volume::layered(self.place.root.clone(), self.place.base.clone());
        let request = Request {
            program: program_at(&volume, &self.program)?,
            directory: std::env::current_dir()?,
            arguments: self.arguments,
            with_children: self.with_children,
            has_window: self.has_window,
            streams,
            resizes,
        };
        let subsystem = || -> Option<Box<dyn Subsystem>> { Some(Box::new(subsystem())) };
        if self.is_alone {
            session::run_alone(&self.place, subsystem, request)
        } else {
            session::run_shared(&self.place, subsystem, &request)
        }
    }
}
