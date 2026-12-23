use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::declarations::{Bundled, Module, Objects, write_declarations};
use crate::error::{Error, Result};
use crate::{Compiler, write};

const LIBRARY: &str = "lib";
const SOURCES: &str = "src";
const OBJECTS: &str = "spv";
const DECLARATIONS: &str = "shaders.rs";
const SLANG: &str = "slang";
const SHARD: &str = "RIKKA_SHARD";
const SHARDS_DONE: &str = "done";

/// The Slang shaders of the package whose build script is running.
///
/// Modules live under `lib/`; every other `.slang` file declares entry points. The build writes
/// `$OUT_DIR/shaders.rs`, which the crate root includes.
#[derive(Debug)]
#[must_use]
pub struct Package {
    root: PathBuf,
    out: PathBuf,
    compiler: Compiler,
    excluded: Vec<PathBuf>,
}

impl Package {
    /// The package Cargo runs this build script for.
    ///
    /// # Errors
    ///
    /// Fails outside a build script, or without `RIKKA_SLANGC` naming the Slang compiler.
    pub fn from_environment() -> Result<Self> {
        let root = PathBuf::from(variable("CARGO_MANIFEST_DIR")?);
        let compiler = Compiler::new(variable("RIKKA_SLANGC")?).include(root.join(LIBRARY));
        println!("cargo::rerun-if-env-changed=RIKKA_SLANGC");
        watch(&root);
        Ok(Self {
            out: PathBuf::from(variable("OUT_DIR")?),
            root,
            compiler,
            excluded: Vec::new(),
        })
    }

    /// Lets shaders import the modules of another package, named by its path from this one.
    pub fn imports(mut self, package: impl AsRef<Path>) -> Self {
        let library = self.root.join(package).join(LIBRARY);
        watch(&library);
        self.compiler = self.compiler.include(library);
        self
    }

    /// Leaves out the shaders of a folder that the build script compiles by itself.
    pub fn excluding(mut self, folder: impl AsRef<Path>) -> Self {
        self.excluded.push(self.root.join(folder));
        self
    }

    pub fn vulkan_memory_model(mut self) -> Self {
        self.compiler = self.compiler.vulkan_memory_model();
        self
    }

    pub fn precise_floating_point(mut self) -> Self {
        self.compiler = self.compiler.precise_floating_point();
        self
    }

    pub fn packed(mut self) -> Self {
        self.compiler = self.compiler.packed();
        self
    }

    /// Compiles every shader and declares them in `$OUT_DIR/shaders.rs`.
    ///
    /// # Errors
    ///
    /// Fails when a shader does not compile or two shaders would share a constant.
    pub fn build(self) -> Result<()> {
        let library = self.root.join(LIBRARY);
        let mut shaders = Vec::new();
        slang_files(
            &self.root,
            &|folder| {
                folder == library
                    || folder == self.root.join(SOURCES)
                    || self.excluded.iter().any(|excluded| folder == excluded)
            },
            &mut shaders,
        )?;
        let objects = in_parallel(
            &shaders,
            || Ok(()),
            |(), shader| {
                let included = format!("{OBJECTS}/{}", dotted(&self.root, shader));
                let directory = self.out.join(&included);
                self.compiler.object(shader, &directory)?;
                Ok(Objects {
                    directory,
                    included,
                })
            },
        )?;
        let mut bundled = modules(&library)?;
        for module in &mut bundled {
            let copy = self.out.join(LIBRARY).join(&module.bundled.included);
            let folder = copy.parent().unwrap_or(&self.out);
            std::fs::create_dir_all(folder).map_err(|source| Error::Write {
                path: folder.to_owned(),
                source,
            })?;
            write(&copy, crate::read(&module.path)?)?;
            module.bundled.included = format!("{LIBRARY}/{}", module.bundled.included);
        }
        write_declarations(&self.out.join(DECLARATIONS), &objects, &bundled)
    }
}

/// The importable modules under a `lib` folder: `a/b.slang` is `a.b`.
///
/// # Errors
///
/// Fails when the folder cannot be read.
pub fn modules(library: &Path) -> Result<Vec<Module>> {
    if !library.is_dir() {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    slang_files(library, &|_| false, &mut files)?;
    Ok(files
        .into_iter()
        .map(|path| Module {
            bundled: Bundled {
                name: dotted(library, &path),
                included: relative(library, &path),
            },
            path,
        })
        .collect())
}

/// The name and the text of every module in the folder `library`.
///
/// # Errors
///
/// Returns an error if a module cannot be read.
pub fn module_sources(library: &Path) -> Result<Vec<(String, String)>> {
    modules(library)?
        .into_iter()
        .map(|module| {
            let text = std::fs::read_to_string(&module.path).map_err(|source| Error::Read {
                path: module.path,
                source,
            })?;
            Ok((module.bundled.name, text))
        })
        .collect()
}

/// Runs this build script's share of `items`, whose `work` leaves its results in `$OUT_DIR`.
///
/// Cargo runs a build script once, with every item. `cargo rikka` runs one that declares
/// `build-shards` several times at once, each with a share of the items, and then once more with
/// everything the shares left in `$OUT_DIR`. A share ends the process, so this comes first.
///
/// # Errors
///
/// Returns the first failure in the order of `items`.
pub fn in_shards<I: Sync, S, E: Send + From<Error>>(
    items: &[I],
    start: impl Fn() -> Result<S, E> + Sync,
    work: impl Fn(&mut S, &I) -> Result<(), E> + Sync,
) -> Result<(), E> {
    match std::env::var(SHARD).ok().as_deref() {
        None => in_parallel(items, start, work).map(drop),
        Some(SHARDS_DONE) => Ok(()),
        Some(shard) => {
            let (index, count) = shard
                .split_once('/')
                .and_then(|(index, count)| {
                    Some((index.parse::<usize>().ok()?, count.parse::<usize>().ok()?))
                })
                .filter(|(index, count)| index < count)
                .ok_or(Error::Environment(SHARD))?;
            let share: Vec<&I> = items.iter().skip(index).step_by(count).collect();
            in_parallel(&share, start, |state, item| work(state, item))?;
            std::process::exit(0);
        }
    }
}

fn in_parallel<I: Sync, S, T: Send, E: Send>(
    items: &[I],
    start: impl Fn() -> Result<S, E> + Sync,
    work: impl Fn(&mut S, &I) -> Result<T, E> + Sync,
) -> Result<Vec<T>, E> {
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(items.len());
    let run = || -> Vec<(usize, Result<T, E>)> {
        let mut state = match start() {
            Ok(state) => state,
            Err(error) => return vec![(0, Err(error))],
        };
        let mut finished = Vec::new();
        loop {
            let at = next.fetch_add(1, Ordering::Relaxed);
            let Some(item) = items.get(at) else {
                return finished;
            };
            finished.push((at, work(&mut state, item)));
        }
    };
    let mut finished: Vec<(usize, Result<T, E>)> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..threads).map(|_| scope.spawn(run)).collect();
        threads
            .into_iter()
            .flat_map(|thread| match thread.join() {
                Ok(finished) => finished,
                Err(panic) => std::panic::resume_unwind(panic),
            })
            .collect()
    });
    finished.sort_by_key(|(at, _)| *at);
    finished.into_iter().map(|(_, result)| result).collect()
}

fn variable(name: &'static str) -> Result<String> {
    std::env::var(name).map_err(|_| Error::Environment(name))
}

fn watch(path: &Path) {
    println!("cargo::rerun-if-changed={}", path.display());
}

fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .into_owned()
}

fn dotted(root: &Path, path: &Path) -> String {
    relative(root, &path.with_extension("")).replace('/', ".")
}

fn slang_files(
    folder: &Path,
    skipped: &impl Fn(&Path) -> bool,
    found: &mut Vec<PathBuf>,
) -> Result<()> {
    let failed = |source| Error::Read {
        path: folder.to_owned(),
        source,
    };
    let mut entries: Vec<PathBuf> = std::fs::read_dir(folder)
        .map_err(failed)?
        .map(|entry| Ok(entry.map_err(failed)?.path()))
        .collect::<Result<_>>()?;
    entries.sort();
    for path in entries {
        if path.is_dir() {
            if !skipped(&path) {
                slang_files(&path, skipped, found)?;
            }
        } else if path.extension().is_some_and(|extension| extension == SLANG) {
            found.push(path);
        }
    }
    Ok(())
}
