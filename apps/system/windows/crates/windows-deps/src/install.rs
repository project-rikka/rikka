use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rikka_net::CancelToken;
use rikka_sync::Mutex;
use windows_files::Staging;
use windows_prefix::{ExclusiveLock, Prefix, WindowsVersion};
use windows_registry::{KeyPath, RootKey, Value};

use crate::cache::DownloadCache;
use crate::catalog::Plan;
use crate::dependency::{
    Data, Dependency, Download, Executable, Extract, Folder, LegacyWindows, Register, RunInstaller,
    Step,
};
use crate::error::{Error, Result, io};
use crate::executor::{Executor, ExitCode, Invocation, Program};
use crate::extract;
use crate::fonts;
use crate::mono;
use crate::record;

const DLL_OVERRIDES: &str = "Software\\Wine\\DllOverrides";

const FONT_REPLACEMENTS: &str = "Software\\Wine\\Fonts\\Replacements";

const FONT_KEYS: [&str; 2] = [
    "Software\\Microsoft\\Windows NT\\CurrentVersion\\Fonts",
    "Software\\Microsoft\\Windows\\CurrentVersion\\Fonts",
];

const FONTS_FOLDER: &str = "windows/Fonts";

const WINECFG: &str = "C:\\windows\\system32\\winecfg.exe";

const REGSVR32: &str = "regsvr32.exe";

const MSI_UNINSTALLED: &[u32] = &[0, 1605, 1641, 3010];

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub dependency: &'static str,
    pub stage: Stage,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stage {
    Downloading {
        file: &'static str,
        progress: rikka_net::Progress,
    },
    Verifying {
        file: &'static str,
    },
    Extracting {
        file: &'static str,
        done: u64,
        total: u64,
    },
    Running {
        program: Program,
    },
    Configuring,
    Installed,
}

type Report = Arc<Mutex<Box<dyn FnMut(Event) + Send>>>;

#[must_use]
pub struct Install<'a> {
    prefix: &'a Prefix,
    cache: &'a DownloadCache,
    cancel: CancelToken,
    report: Report,
}

impl fmt::Debug for Install<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Install")
            .field("prefix", self.prefix.id())
            .field("cache", &self.cache.root())
            .finish_non_exhaustive()
    }
}

impl<'a> Install<'a> {
    pub fn new(prefix: &'a Prefix, cache: &'a DownloadCache) -> Install<'a> {
        Install {
            prefix,
            cache,
            cancel: CancelToken::new(),
            report: Arc::new(Mutex::new(Box::new(|_| {}))),
        }
    }

    pub fn cancel_token(mut self, token: CancelToken) -> Install<'a> {
        self.cancel = token;
        self
    }

    pub fn on_event(mut self, report: impl FnMut(Event) + Send + 'static) -> Install<'a> {
        self.report = Arc::new(Mutex::new(Box::new(report)));
        self
    }

    pub fn run(self, plan: &Plan, executor: &mut dyn Executor) -> Result<()> {
        let mut session = Session {
            install: &self,
            executor,
            running: false,
            lock: None,
        };
        let result = plan
            .dependencies()
            .iter()
            .try_for_each(|dependency| session.dependency(dependency));
        let quieted = session.quiet();
        result.and(quieted)
    }

    fn report(&self, dependency: &'static Dependency, stage: Stage) {
        (self.report.lock())(Event {
            dependency: dependency.id,
            stage,
        });
    }
}

struct Session<'s, 'a> {
    install: &'s Install<'a>,
    executor: &'s mut dyn Executor,
    running: bool,
    lock: Option<ExclusiveLock>,
}

struct Context {
    dependency: &'static Dependency,
    files: HashMap<&'static str, PathBuf>,
    work: Staging,
    fonts: Vec<PathBuf>,
}

impl Session<'_, '_> {
    fn dependency(&mut self, dependency: &'static Dependency) -> Result<()> {
        let prefix = self.install.prefix;
        let work = Staging::claim(
            self.install.cache.root(),
            &format!("{}-{}", prefix.id().as_str(), dependency.id),
        )?;
        fs::create_dir_all(work.path()).map_err(io("create", work.path()))?;
        let mut context = Context {
            dependency,
            files: HashMap::new(),
            work,
            fonts: Vec::new(),
        };
        for step in dependency.steps {
            self.step(&mut context, step)?;
        }
        self.offline()?;
        record::record(prefix, dependency)?;
        self.lock = None;
        self.install.report(dependency, Stage::Installed);
        Ok(())
    }

    fn step(&mut self, context: &mut Context, step: &Step) -> Result<()> {
        if self.install.cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        if step.is_offline() {
            self.offline()?;
            if !matches!(step, Step::Extract(_)) {
                self.install.report(context.dependency, Stage::Configuring);
            }
        }
        match step {
            Step::Download(download) => self.download(context, download),
            Step::RunInstaller(installer) => self.run_installer(context, installer),
            Step::Extract(extract) => self.extract(context, extract),
            Step::Register(register) => self.register(context, register),
            Step::RemoveFiles { folder, files } => {
                let folder = self.folder(context, *folder);
                files
                    .iter()
                    .try_for_each(|file| extract::remove_if_present(&folder.join(file)))
            }
            Step::Registry(values) => self.edit(|registry| {
                for value in *values {
                    let data = match value.data {
                        Data::String(text) => Value::from(text),
                        Data::Dword(number) => Value::from(number),
                    };
                    registry.set_value(&KeyPath::parse(value.key)?, value.name, data)?;
                }
                Ok(())
            }),
            Step::DllOverrides { dlls, mode } => self.edit(|registry| {
                let key = KeyPath::new(RootKey::CurrentUser, DLL_OVERRIDES);
                for dll in *dlls {
                    registry.set_value(&key, dll, mode.as_registry_str())?;
                }
                Ok(())
            }),
            Step::RegisterFonts => self.register_fonts(context),
            Step::FontReplacements(replacements) => self.edit(|registry| {
                let key = KeyPath::new(RootKey::CurrentUser, FONT_REPLACEMENTS);
                for replacement in *replacements {
                    registry.set_value(&key, replacement.alias, replacement.font)?;
                }
                Ok(())
            }),
            Step::RemoveWineMono => self.remove_wine_mono(context),
            Step::AsWindows { version, steps } => self.as_windows(context, *version, steps),
        }
    }

    fn download(&mut self, context: &mut Context, download: &Download) -> Result<()> {
        let install = self.install;
        let dependency = context.dependency;
        install.report(
            dependency,
            Stage::Verifying {
                file: download.file_name,
            },
        );
        let cached = match install.cache.cached(download)? {
            Some(path) => path,
            None => {
                let report = Arc::clone(&install.report);
                let file = download.file_name;
                install
                    .cache
                    .fetch(download, &install.cancel, move |progress| {
                        (report.lock())(Event {
                            dependency: dependency.id,
                            stage: Stage::Downloading { file, progress },
                        });
                    })?
            }
        };
        let linked = context.work.path().join(download.file_name);
        extract::remove_if_present(&linked)?;
        if fs::hard_link(&cached, &linked).is_err() {
            fs::copy(&cached, &linked).map_err(io("copy", &cached))?;
        }
        context.files.insert(download.file_name, linked);
        Ok(())
    }

    fn run_installer(&mut self, context: &Context, installer: &RunInstaller) -> Result<()> {
        let path = match installer.program {
            Executable::Downloaded(file) => context.downloaded(file),
            Executable::Extracted(file) => context.work.path().join(file.to_lowercase()),
        };
        let invocation = Invocation {
            program: Program::Host(path),
            arguments: installer
                .arguments
                .iter()
                .map(|&argument| argument.to_owned())
                .collect(),
            dll_overrides: installer.dll_overrides.to_vec(),
        };
        self.run_expecting(context.dependency, &invocation, installer.success)
    }

    fn folder(&self, context: &Context, folder: Folder) -> PathBuf {
        let prefix = self.install.prefix;
        match folder {
            Folder::System32 => prefix.system32(),
            Folder::SysWow64 => prefix.syswow64(),
            Folder::Fonts => prefix.drive_c().join(FONTS_FOLDER),
            Folder::DriveC(path) => prefix.drive_c().join(path.replace('\\', "/")),
            Folder::Work => context.work.path().to_owned(),
        }
    }

    fn extract(&mut self, context: &mut Context, extract: &Extract) -> Result<()> {
        let destination = self.folder(context, extract.into);
        let install = self.install;
        let dependency = context.dependency;
        let file = extract.from.file();
        let placed = extract::extract(
            extract,
            &context.downloaded(file),
            &destination,
            &install.cancel,
            |done, total| install.report(dependency, Stage::Extracting { file, done, total }),
        )?;
        if extract.into == Folder::Fonts {
            context.fonts.extend(placed);
        }
        Ok(())
    }

    fn register(&mut self, context: &Context, register: &Register) -> Result<()> {
        let invocation = Invocation {
            program: Program::Windows(format!(
                "{}\\{REGSVR32}",
                register.architecture.windows_system_dir()
            )),
            arguments: ["/s"]
                .into_iter()
                .chain(register.dlls.iter().copied())
                .map(str::to_owned)
                .collect(),
            dll_overrides: Vec::new(),
        };
        self.run_expecting(context.dependency, &invocation, &[0])
    }

    fn register_fonts(&mut self, context: &Context) -> Result<()> {
        let mut entries = Vec::new();
        for path in &context.fonts {
            let bytes = fs::read(path).map_err(io("read", path))?;
            let faces = fonts::faces(&bytes)
                .filter(|faces| !faces.is_empty())
                .ok_or_else(|| Error::UnreadableFont { path: path.clone() })?;
            let file = file_name(path);
            entries.extend(
                faces
                    .iter()
                    .map(|face| (face.registry_name(), file.clone())),
            );
        }
        self.edit(|registry| {
            for key in FONT_KEYS {
                let key = KeyPath::new(RootKey::LocalMachine, key);
                for (name, file) in &entries {
                    registry.set_value(&key, name, file.as_str())?;
                }
            }
            Ok(())
        })
    }

    fn remove_wine_mono(&mut self, context: &Context) -> Result<()> {
        let products = mono::products(&self.offline()?.registry()?);
        if products.is_empty() {
            return Ok(());
        }
        for product in products {
            let invocation = Invocation {
                program: Program::Windows(mono::MSIEXEC.to_owned()),
                arguments: vec!["/x".to_owned(), product, "/qn".to_owned()],
                dll_overrides: Vec::new(),
            };
            self.run_expecting(context.dependency, &invocation, MSI_UNINSTALLED)?;
        }
        self.install.report(context.dependency, Stage::Configuring);
        mono::clean_up(self.offline()?)
    }

    fn as_windows(
        &mut self,
        context: &mut Context,
        version: LegacyWindows,
        steps: &[Step],
    ) -> Result<()> {
        let configured = self.install.prefix.metadata()?.settings;
        let cancel = self.install.cancel.clone();
        self.winecfg(context.dependency, version.winecfg_name(), &cancel)?;
        let result = steps.iter().try_for_each(|step| self.step(context, step));
        let name = match configured.version {
            Some(WindowsVersion::Windows11) => "win11",
            Some(WindowsVersion::Windows10) | None => "win10",
        };
        let restored = self
            .winecfg(context.dependency, name, &CancelToken::new())
            .and_then(|()| match configured.version {
                Some(_) => self
                    .offline()?
                    .apply_settings(&configured)
                    .map_err(Error::from),
                None => Ok(()),
            });
        match (result, restored) {
            (Err(error), Err(restore)) => {
                tracing::warn!(%restore, "failed to restore the windows version");
                Err(error)
            }
            (result, restored) => result.and(restored),
        }
    }

    fn winecfg(
        &mut self,
        dependency: &'static Dependency,
        version: &str,
        cancel: &CancelToken,
    ) -> Result<()> {
        let invocation = Invocation {
            program: Program::Windows(WINECFG.to_owned()),
            arguments: vec!["-v".to_owned(), version.to_owned()],
            dll_overrides: Vec::new(),
        };
        let code = self.launch(dependency, &invocation, cancel)?;
        accept(&invocation, code, &[0])
    }

    fn run_expecting(
        &mut self,
        dependency: &'static Dependency,
        invocation: &Invocation,
        success: &[u32],
    ) -> Result<()> {
        let cancel = self.install.cancel.clone();
        let code = self.launch(dependency, invocation, &cancel)?;
        accept(invocation, code, success)
    }

    fn launch(
        &mut self,
        dependency: &'static Dependency,
        invocation: &Invocation,
        cancel: &CancelToken,
    ) -> Result<ExitCode> {
        self.lock = None;
        self.install.report(
            dependency,
            Stage::Running {
                program: invocation.program.clone(),
            },
        );
        self.running = true;
        let outcome = self.executor.run(invocation, cancel);
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        outcome.map_err(|source| Error::Execution {
            program: invocation.program.to_string(),
            source,
        })
    }

    fn edit(
        &mut self,
        edit: impl FnOnce(&mut windows_registry::Registry) -> windows_registry::Result<()>,
    ) -> Result<()> {
        Ok(self.offline()?.edit_registry(edit)?)
    }

    fn offline(&mut self) -> Result<&ExclusiveLock> {
        let prefix = self.install.prefix;
        if !prefix.is_initialized() {
            return Err(windows_prefix::Error::NotInitialized(prefix.id().clone()).into());
        }
        if self.running {
            self.executor.shut_down().map_err(Error::ShutDown)?;
            self.running = false;
        }
        match &mut self.lock {
            Some(lock) => Ok(lock),
            slot => Ok(slot.insert(prefix.lock_exclusive()?)),
        }
    }

    fn quiet(&mut self) -> Result<()> {
        self.lock = None;
        if self.running {
            self.running = false;
            self.executor.shut_down().map_err(Error::ShutDown)?;
        }
        Ok(())
    }
}

impl Context {
    fn downloaded(&self, file: &str) -> PathBuf {
        self.files
            .get(file)
            .cloned()
            .unwrap_or_else(|| self.work.path().join(file))
    }
}

fn accept(invocation: &Invocation, code: ExitCode, success: &[u32]) -> Result<()> {
    if code.is_one_of(success) {
        Ok(())
    } else {
        Err(Error::Failed {
            program: invocation.program.to_string(),
            code: code.0,
        })
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}
