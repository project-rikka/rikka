use std::fmt;
use std::fs::{self, File};
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::io;
use std::os::unix::fs::{DirBuilderExt as _, MetadataExt as _};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use anyhow::{Context as _, Result, bail, ensure};

const HOMES: &str = "target/nt-lab/homes";
const HOMES_VARIABLE: &str = "RIKKA_NT_LAB";
const TEMPLATE: &str = "clean";
const RUNTIME: &str = "rikka-nt";
const COMMAND: &str = "rikka-cli";
const EGL_VARIABLE: &str = "LD_LIBRARY_PATH";
const DRIVER_KERNEL: &str = "rikka-nt-ring0";
const DRIVER_KERNEL_VARIABLE: &str = "RIKKA_NT_RING0_PATH";

pub(crate) struct Home {
    folder: PathBuf,
    transient: PathBuf,
}

pub(crate) enum End {
    Exited(ExitStatus),
    Stopped(Duration),
}

impl fmt::Display for End {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Exited(status) => write!(formatter, "ended with {status}"),
            Self::Stopped(after) => {
                write!(formatter, "still running after {} s", after.as_secs())
            }
        }
    }
}

fn homes() -> Result<PathBuf> {
    let folder = std::env::var_os(HOMES_VARIABLE).unwrap_or_else(|| HOMES.into());
    Ok(std::path::absolute(folder)?)
}

fn transient(folder: &Path) -> Result<PathBuf> {
    let session = std::env::var_os("XDG_RUNTIME_DIR").context("XDG_RUNTIME_DIR is not set")?;
    let mut hasher = DefaultHasher::new();
    folder.hash(&mut hasher);
    let name = format!("{:016x}", hasher.finish());
    Ok(Path::new(&session).join("nt-lab").join(name))
}

fn copy(from: &Path, to: &Path) -> Result<()> {
    let status = Command::new("cp")
        .args(["-a", "--reflink=auto"])
        .args([from, to])
        .status()
        .context("failed to start cp")?;
    ensure!(status.success(), "failed to copy {}", from.display());
    Ok(())
}

impl Home {
    fn named(name: &str) -> Result<Self> {
        ensure!(
            !name.is_empty() && !name.contains(['/', '.']),
            "`{name}` cannot name a home"
        );
        let folder = homes()?.join(name);
        Ok(Self {
            transient: transient(&folder)?,
            folder,
        })
    }

    pub(crate) fn open(name: &str) -> Result<Self> {
        let home = Self::named(name)?;
        ensure!(
            home.folder.is_dir(),
            "no home `{name}`; make it with `nt-lab new {name}`"
        );
        Ok(home)
    }

    pub(crate) fn create(name: &str) -> Result<()> {
        let home = Self::named(name)?;
        ensure!(!home.folder.exists(), "`{name}` exists already");
        let template = Self::named(TEMPLATE)?;
        if !template.folder.exists() {
            let result = template.prepare();
            if result.is_err() {
                fs::remove_dir_all(&template.folder)?;
            }
            result?;
        }
        if name != TEMPLATE {
            copy(&template.folder, &home.folder)?;
        }
        println!("{}", home.folder.display());
        Ok(())
    }

    fn prepare(&self) -> Result<()> {
        fs::create_dir_all(&self.folder)?;
        let status = self.windows(&["prepare".to_owned()])?.status()?;
        ensure!(status.success(), "failed to prepare Windows");
        self.stop()
    }

    fn surround(&self, command: &mut Command) -> Result<()> {
        for (variable, name) in [
            ("HOME", "home"),
            ("XDG_CACHE_HOME", "cache"),
            ("XDG_CONFIG_HOME", "config"),
            ("XDG_DATA_HOME", "data"),
            ("XDG_STATE_HOME", "state"),
        ] {
            let folder = self.folder.join(name);
            fs::create_dir_all(&folder)?;
            command.env(variable, folder);
        }
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&self.transient)?;
        command.env("XDG_RUNTIME_DIR", &self.transient);
        let session = std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_default();
        for display in ["WAYLAND_DISPLAY", "PIPEWIRE_REMOTE"] {
            let socket = match (std::env::var_os(display), display) {
                (Some(socket), _) => socket,
                (None, "PIPEWIRE_REMOTE") => "pipewire-0".into(),
                (None, _) => continue,
            };
            command.env(display, Path::new(&session).join(socket));
        }
        let driver_kernel = rikka_open::companion(DRIVER_KERNEL);
        if let Some(folder) = driver_kernel.parent().filter(|folder| folder.is_absolute()) {
            command.env(DRIVER_KERNEL_VARIABLE, folder);
        }
        if std::env::var_os(EGL_VARIABLE).is_none() {
            command.env(EGL_VARIABLE, dispatcher()?);
        }
        Ok(())
    }

    pub(crate) fn windows(&self, arguments: &[String]) -> Result<Command> {
        let mut command = Command::new(rikka_open::companion(COMMAND));
        command.arg("windows").args(arguments);
        self.surround(&mut command)?;
        Ok(command)
    }

    pub(crate) fn run(
        &self,
        program: &[String],
        folder: Option<&Path>,
        filter: &str,
        limit: Option<Duration>,
    ) -> Result<End> {
        self.stop()?;
        let mut command = Command::new(rikka_open::companion(RUNTIME));
        command
            .args(["--with-children", "--window"])
            .args(program)
            .env("RUST_LOG", filter)
            .stdin(Stdio::null());
        self.surround(&mut command)?;
        if let Some(folder) = folder {
            command.current_dir(folder);
        }
        fs::create_dir_all(self.session())?;
        command.stderr(File::create(self.program_log())?);
        let child = command.spawn().context("failed to start rikka-nt")?;
        let end = match limit {
            Some(limit) => self.end_after(child, limit)?,
            None => End::Exited(wait(child)?),
        };
        io::copy(&mut File::open(self.program_log())?, &mut io::stderr())?;
        Ok(end)
    }

    fn end_after(&self, child: Child, limit: Duration) -> Result<End> {
        let (tell, told) = mpsc::channel();
        let waiting = thread::spawn(move || {
            let _ = tell.send(wait(child));
        });
        let end = match told.recv_timeout(limit) {
            Ok(status) => End::Exited(status?),
            Err(RecvTimeoutError::Timeout) => {
                self.stop()?;
                End::Stopped(limit)
            }
            Err(RecvTimeoutError::Disconnected) => bail!("lost the program"),
        };
        let _ = waiting.join();
        Ok(end)
    }

    pub(crate) fn stop(&self) -> Result<()> {
        let status = self.windows(&["stop".to_owned()])?.status()?;
        ensure!(status.success(), "failed to end the programs");
        Ok(())
    }

    fn session(&self) -> PathBuf {
        self.transient.join("rikka/nt/person")
    }

    fn program_log(&self) -> PathBuf {
        self.session().join("program-log")
    }

    pub(crate) fn forget_ended_program_log(&self) -> Result<()> {
        if self.processes().is_ok_and(|running| !running.is_empty()) {
            return Ok(());
        }
        match fs::remove_file(self.program_log()) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error.into()),
            _ => Ok(()),
        }
    }

    pub(crate) fn log(&self) -> Result<String> {
        let path = self.session().join("log");
        let of_session =
            fs::read(&path).with_context(|| format!("no log at {}", path.display()))?;
        let mut bytes = match fs::read(self.program_log()) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(error).context("failed to read the program's log"),
        };
        bytes.extend(of_session);
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    pub(crate) fn processes(&self) -> Result<Vec<(i32, String)>> {
        let server = fs::read_to_string(self.session().join("server"))
            .context("nothing runs in this home")?;
        let server: i32 = server.trim().parse()?;
        let mut processes = Vec::new();
        for entry in fs::read_dir("/proc")?.flatten() {
            let Some(id) = entry
                .file_name()
                .to_str()
                .and_then(|name| name.parse().ok())
            else {
                continue;
            };
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            let is_own = metadata.uid() == unsafe { libc::getuid() };
            if is_own && id != server && unsafe { libc::getsid(id) } == server {
                let name = fs::read_to_string(entry.path().join("comm")).unwrap_or_default();
                processes.push((id, name.trim().to_owned()));
            }
        }
        processes.sort_unstable();
        Ok(processes)
    }
}

fn wait(mut child: Child) -> io::Result<ExitStatus> {
    child.wait()
}

fn dispatcher() -> Result<PathBuf> {
    let found = Command::new("nix")
        .args(["build", "--no-link", "--print-out-paths"])
        .args(["--inputs-from", ".", "nixpkgs#libglvnd"])
        .output()
        .context("failed to start nix")?;
    ensure!(
        found.status.success(),
        "failed to find libglvnd: {}",
        String::from_utf8_lossy(&found.stderr)
    );
    let paths = String::from_utf8(found.stdout)?;
    let path = paths.lines().next().context("nix printed no path")?;
    Ok(Path::new(path).join("lib"))
}
