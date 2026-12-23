use std::ffi::OsString;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Instant;

use anyhow::{Context, Result, bail};
use serde::Serialize;

use crate::engine::{Built, Engine, TestOptions, launcher};
use crate::executor::{Executor, Local, LostBlobs, Remote};
use crate::plan::{Cargo, Goal, Metadata, Plan, Platform, Variant, owners, violations};
use crate::protocol::reapi;
use crate::settings::{self, Place};
use crate::store::{Limits, Realm, Store, remove};
use crate::toolchain::{Bundle, Linkage, Toolchain, realise, store_paths};
use crate::tree::{Digest, File, Folder, Source, Visitor};

mod conform;
mod format;
mod report;

pub(crate) use conform::{conform, is_stand_in, stand_in};
use format::formatted;

const TOOLCHAIN_MISSING: &str =
    "the Nix toolchain is not described; run inside `nix develop`, which sets RIKKA_TOOLCHAIN";
const PROGRAMS: &str = "target/rikka";
const MANIFEST: &str = "programs.json";
const ENGINE_VARIABLE: &str = "RIKKA_CHROMIUM_PATH";
const ENGINE_USER: &str = "rikka-web";
const ENGINE_PROGRAM: &str = "chrome";

#[derive(Debug)]
pub(crate) struct Checkout {
    root: PathBuf,
    workspace: PathBuf,
    toolchain: Toolchain,
    state: PathBuf,
}

#[derive(Debug)]
pub(crate) struct Workshop {
    checkout: Checkout,
    executor: Arc<Executor>,
    timings: bool,
    begun: Instant,
}

#[derive(Debug, Serialize)]
struct PlacedProgram {
    name: String,
    file: String,
    packages: Vec<String>,
}

#[derive(Debug)]
pub(crate) struct Tests {
    pub(crate) large: bool,
    pub(crate) no_run: bool,
    pub(crate) show_output: bool,
    pub(crate) system_gpu: bool,
    pub(crate) junit: Option<PathBuf>,
    pub(crate) features: Vec<String>,
    pub(crate) arguments: Vec<String>,
}

impl Checkout {
    pub(crate) fn find(description: Option<&Path>) -> Result<Self> {
        let (root, workspace) = folders()?;
        Ok(Self {
            root,
            workspace,
            toolchain: Toolchain::read(description.context(TOOLCHAIN_MISSING)?)?,
            state: state_folder()?,
        })
    }

    fn store(&self) -> Result<Store> {
        Store::open(&self.state, Realm::Local)
    }

    fn realise(&self, bundles: &[Bundle], paths: &[PathBuf]) -> Result<()> {
        realise(&self.root, bundles, paths)
    }

    fn realise_rust(&self) -> Result<()> {
        self.realise(&[Bundle::Host], std::slice::from_ref(&self.toolchain.rust))
    }
}

impl Workshop {
    pub(crate) fn open(checkout: Checkout, timings: bool) -> Result<Self> {
        let begun = Instant::now();
        let toolchain = &checkout.toolchain;
        let main = settings::main_checkout(&checkout.root);
        let folders: Vec<&Path> = std::iter::once(checkout.root.as_path())
            .chain(main.as_deref())
            .collect();
        let executor = match Place::read(&folders)? {
            Place::Local => {
                checkout.realise(&[Bundle::Sandbox, Bundle::Core], &toolchain.core_paths())?;
                let sandbox = toolchain.sandbox();
                Executor::Local(Local::new(
                    checkout.store()?,
                    sandbox,
                    checkout.root.clone(),
                ))
            }
            Place::Remote { jobs } => {
                let key = settings::buildbuddy_key(&folders)?;
                let store = Store::open(&checkout.state, Realm::Remote)?;
                Executor::Remote(Remote::connect(&key, toolchain.images(), store, jobs)?)
            }
        };
        checkout.realise_rust()?;
        Ok(Self {
            checkout,
            executor: Arc::new(executor),
            timings,
            begun,
        })
    }

    fn cargo(&self) -> Cargo<'_> {
        Cargo {
            toolchain: &self.checkout.toolchain,
            root: &self.checkout.root,
            workspace: &self.checkout.workspace,
            store: self.executor.store(),
        }
    }

    fn metadata(&self) -> Result<Metadata> {
        let cargo = self.cargo();
        cargo.metadata(&cargo.state()?)
    }

    async fn work<T>(
        &self,
        goal: &Goal,
        variant: &Variant,
        packages: &[String],
        options: &TestOptions,
        place: impl AsyncFn(&Engine, &Built) -> Result<T>,
    ) -> Result<(Built, Option<T>)> {
        let checkout = &self.checkout;
        if self.executor.is_local() {
            if variant.platform == Platform::Windows {
                checkout.realise(&[Bundle::Cross], &checkout.toolchain.cross_paths())?;
            }
            if matches!(goal, Goal::Test { .. }) {
                checkout.realise(&[Bundle::Graphics], &checkout.toolchain.graphics_paths())?;
            }
        } else if options.system_gpu {
            bail!("BuildBuddy cannot use this machine's GPU; turn remote builds off to test on it");
        }
        if matches!(goal, Goal::Test { .. }) {
            let hrtf = PathBuf::from(&checkout.toolchain.hrtf);
            checkout.realise(&[Bundle::Programs], &[hrtf])?;
        }
        let done = self
            .recovering(async || {
                let plan = Plan::new(&self.cargo(), goal, variant.clone(), packages)?;
                let toolchain = checkout.toolchain.clone();
                let engine = Engine::new(plan, toolchain, self.executor.clone())?;
                let built = engine.run(goal, options).await?;
                if let Some(lost) = built.lost {
                    bail!(lost);
                }
                let placed = match built.failures {
                    0 => Some(place(&engine, &built).await?),
                    _ => None,
                };
                Ok((built, placed))
            })
            .await?;
        report::summarize(&done.0, &self.executor, self.begun, self.timings);
        if let Some(swept) = self.executor.store().sweep_daily()? {
            report::swept(&swept);
        }
        Ok(done)
    }

    async fn recovering<T>(&self, work: impl AsyncFn() -> Result<T>) -> Result<T> {
        let first = work().await;
        if !first
            .as_ref()
            .is_err_and(|error| LostBlobs::of(error).is_some())
        {
            return first;
        }
        eprintln!("BuildBuddy dropped files of an earlier build; building them again");
        self.executor.store().forget_remote()?;
        let second = work().await;
        if let Err(error) = &second
            && LostBlobs::of(error).is_some()
        {
            self.executor.store().forget_remote()?;
        }
        second
    }
}

pub(crate) async fn build(
    shop: &Workshop,
    packages: &[String],
    programs: &[String],
    variant: Variant,
    out: Option<&Path>,
) -> Result<bool> {
    let goal = Goal::Build {
        programs: programs.to_vec(),
    };
    let owners = match programs {
        [] => packages.to_vec(),
        programs => owners(&shop.metadata()?, programs)?,
    };
    let options = TestOptions::default();
    let (built, _) = shop
        .work(&goal, &variant, &owners, &options, async |engine, built| {
            let Some(out) = out else {
                return Ok(());
            };
            let placed = place_programs(shop, engine, built, &variant, out).await?;
            let path = out.join(MANIFEST);
            std::fs::write(&path, serde_json::to_vec_pretty(&placed)?)
                .with_context(|| format!("failed to write {}", path.display()))
        })
        .await?;
    Ok(built.failures == 0)
}

pub(crate) async fn check(shop: &Workshop, packages: &[String], variant: Variant) -> Result<bool> {
    let formatted = formatted(&shop.checkout, shop.executor.store(), true)?;
    let violations = violations(&shop.metadata()?, &shop.checkout.root);
    for violation in &violations {
        eprintln!("error: {violation}");
    }
    let options = TestOptions::default();
    let (built, _) = shop
        .work(&Goal::Check, &variant, packages, &options, nothing)
        .await?;
    for unused in &built.unused {
        eprintln!("error: {unused}");
    }
    Ok(formatted && violations.is_empty() && built.failures == 0 && built.unused.is_empty())
}

pub(crate) async fn test(shop: &Workshop, packages: &[String], tests: Tests) -> Result<bool> {
    let goal = Goal::Test {
        compile_only: tests.no_run,
    };
    let variant = Variant {
        features: tests.features,
        ..Variant::default()
    };
    let options = TestOptions {
        arguments: tests.arguments,
        large: tests.large,
        system_gpu: tests.system_gpu,
        show_output: tests.show_output,
    };
    let (built, _) = shop
        .work(&goal, &variant, packages, &options, nothing)
        .await?;
    if let Some(path) = &tests.junit {
        std::fs::write(path, report::junit(&built.tests))
            .with_context(|| format!("failed to write {}", path.display()))?;
    }
    Ok(built.failures == 0)
}

pub(crate) async fn document(shop: &Workshop, packages: &[String]) -> Result<bool> {
    let (variant, options) = (Variant::default(), TestOptions::default());
    let (built, _) = shop
        .work(&Goal::Document, &variant, packages, &options, nothing)
        .await?;
    Ok(built.failures == 0)
}

pub(crate) async fn run(
    shop: &Workshop,
    program: &str,
    variant: Variant,
    arguments: &[OsString],
) -> Result<bool> {
    if variant.platform == Platform::Windows {
        bail!("programs built for Windows do not run here");
    }
    let metadata = shop.metadata()?;
    let mut programs = vec![program.to_owned()];
    programs.extend(beside(&metadata, program)?);
    let owners = owners(&metadata, &programs)?;
    let goal = Goal::Build {
        programs: programs.clone(),
    };
    let folder = shop
        .checkout
        .workspace
        .join(PROGRAMS)
        .join(match variant.release {
            true => "release",
            false => "dev",
        });
    let options = TestOptions::default();
    let (_, placed) = shop
        .work(&goal, &variant, &owners, &options, async |engine, built| {
            place_programs(shop, engine, built, &variant, &folder).await?;
            if !uses_engine(engine.plan()) || std::env::var_os(ENGINE_VARIABLE).is_some() {
                return Ok(None);
            }
            let place = shop.checkout.workspace.join(PROGRAMS).join("chromium");
            place_engine(shop, &place).await?;
            Ok(Some(place))
        })
        .await?;
    let Some(chromium) = placed else {
        return Ok(false);
    };

    let shipped = shop.checkout.toolchain.shipped();
    let named: Vec<PathBuf> = shipped
        .iter()
        .flat_map(|(_, path)| store_paths(path.as_bytes()))
        .collect();
    shop.checkout.realise(&[Bundle::Programs], &named)?;
    let error = Command::new(folder.join(program))
        .args(arguments)
        .envs(shipped)
        .envs(chromium.map(|place| (ENGINE_VARIABLE, place)))
        .exec();
    Err(error).with_context(|| format!("failed to start {program}"))
}

async fn nothing(_: &Engine, _: &Built) -> Result<()> {
    Ok(())
}

fn uses_engine(plan: &Plan) -> bool {
    (0..plan.units.len()).any(|unit| plan.placed(unit).name == ENGINE_USER)
}

fn beside(metadata: &Metadata, program: &str) -> Result<Vec<String>> {
    let owner = owners(metadata, &[program.to_owned()])?;
    Ok(metadata
        .packages
        .iter()
        .filter(|package| package.is_ours() && owner.contains(&package.name))
        .flat_map(|package| package.declared().beside)
        .collect())
}

pub(crate) async fn engine(shop: &Workshop, out: &Path) -> Result<bool> {
    shop.recovering(async || place_engine(shop, out).await)
        .await?;
    Ok(true)
}

pub(crate) fn format(checkout: &Checkout, check: bool) -> Result<bool> {
    checkout.realise_rust()?;
    formatted(checkout, &checkout.store()?, check)
}

pub(crate) fn clean(checkout: &Checkout, all: bool) -> Result<bool> {
    if all {
        remove(&checkout.state)?;
    } else {
        report::swept(&checkout.store()?.sweep(Limits::RECENT)?);
    }
    remove(&checkout.workspace.join(PROGRAMS))?;
    Ok(true)
}

async fn place_programs(
    shop: &Workshop,
    engine: &Engine,
    built: &Built,
    variant: &Variant,
    out: &Path,
) -> Result<Vec<PlacedProgram>> {
    let suffix = match variant.platform {
        Platform::Linux => "",
        Platform::Windows => ".exe",
    };
    let mut named = Vec::new();
    let mut placed = Vec::new();
    for (unit, artifact) in &built.artifacts {
        let target = &engine.plan().units[*unit].target;
        if !target.is("bin") {
            continue;
        }
        let file = format!("{}{suffix}", target.name);
        let path = out.join(&file);
        shop.executor.place(&artifact.file, &path).await?;
        placed.push(PlacedProgram {
            name: target.name.clone(),
            file,
            packages: engine
                .plan()
                .reached(*unit)
                .into_iter()
                .map(str::to_owned)
                .collect(),
        });
        if variant.platform == Platform::Linux && variant.linkage == Linkage::Session {
            let bytes = std::fs::read(&path)
                .with_context(|| format!("failed to read {}", path.display()))?;
            named.extend(store_paths(&bytes));
        }
    }
    shop.checkout.realise(&Bundle::RUN_HERE, &named)?;
    Ok(placed)
}

async fn place_engine(shop: &Workshop, out: &Path) -> Result<()> {
    let checkout = &shop.checkout;
    let folder = launcher(&checkout.root, &checkout.toolchain, &shop.executor).await?;
    let stamp = out.join(".digest");
    let digest = folder.digest.to_string();
    if std::fs::read_to_string(&stamp).is_ok_and(|placed| placed == digest) {
        return Ok(());
    }
    remove(out)?;
    let mut files = Listed::default();
    folder.visit(&mut files)?;
    for (path, file) in &files.found {
        shop.executor.place(file, &out.join(path)).await?;
    }
    let program = std::fs::read(out.join("engine").join(ENGINE_PROGRAM))?;
    let mut named = store_paths(&program);
    named.extend(store_paths(&std::fs::read(out.join(ENGINE_PROGRAM))?));
    checkout.realise(&[Bundle::Graphics, Bundle::Core], &named)?;
    std::fs::write(&stamp, digest).with_context(|| format!("failed to write {}", stamp.display()))
}

#[derive(Default)]
struct Listed {
    folder: Vec<String>,
    found: Vec<(PathBuf, File)>,
}

impl Visitor for Listed {
    fn enter(&mut self, folder: &str) -> Result<()> {
        self.folder.push(folder.to_owned());
        Ok(())
    }

    fn leave(&mut self) {
        self.folder.pop();
    }

    fn file(&mut self, name: &str, file: &File) -> Result<()> {
        let mut path: PathBuf = self.folder.iter().collect();
        path.push(name);
        self.found.push((path, *file));
        Ok(())
    }
}

fn folders() -> Result<(PathBuf, PathBuf)> {
    let here = std::env::current_dir().context("failed to find the current folder")?;
    let holds = |folder: &Path, marker: &str| {
        std::fs::read_to_string(folder.join("Cargo.toml"))
            .is_ok_and(|manifest| manifest.lines().any(|line| line == marker))
    };
    let workspace = here
        .ancestors()
        .find(|folder| holds(folder, "[workspace.package]"))
        .context("no workspace of Rikka holds the current folder")?;
    let root = workspace
        .ancestors()
        .find(|folder| folder.join(".git").exists())
        .with_context(|| format!("{} lies in no Git checkout", workspace.display()))?;
    Ok((root.to_owned(), workspace.to_owned()))
}

fn state_folder() -> Result<PathBuf> {
    let cache = match std::env::var_os("XDG_CACHE_HOME").filter(|cache| !cache.is_empty()) {
        Some(cache) => PathBuf::from(cache),
        None => PathBuf::from(std::env::var_os("HOME").context("HOME is not set")?).join(".cache"),
    };
    Ok(cache.join("cargo-rikka"))
}

impl Folder {
    fn visit(&self, visitor: &mut impl Visitor) -> Result<()> {
        crate::tree::visit_folder(
            &self.digest,
            &|digest: &Digest| self.blobs.get(digest).cloned(),
            visitor,
        )
    }

    pub(crate) fn file(&self, name: &str) -> Result<Option<File>> {
        use prost::Message;

        let Some(Source::Bytes(bytes)) = self.blobs.get(&self.digest) else {
            bail!("a folder lacks its listing");
        };
        let directory = reapi::Directory::decode(bytes.clone())?;
        directory
            .files
            .iter()
            .find(|file| file.name == name)
            .map(|file| {
                let digest = file.digest.as_ref().context("a file has no digest")?;
                Ok(File {
                    digest: Digest::from_message(digest)?,
                    executable: file.is_executable,
                })
            })
            .transpose()
    }
}
