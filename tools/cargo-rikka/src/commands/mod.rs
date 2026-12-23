use std::ffi::OsString;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Instant;

use anyhow::{Context, Result, bail};
use serde::Serialize;

use crate::engine::{Built, Engine, TestOptions, launcher};
use crate::executor::{Executor, Local, Remote};
use crate::plan::{Cargo, Goal, Metadata, Plan, Platform, Variant, owners, violations};
use crate::protocol::reapi;
use crate::settings::{self, Place};
use crate::store::{Realm, Store, remove};
use crate::toolchain::{Linkage, Toolchain, realise, store_paths};
use crate::tree::{Digest, File, Folder, Source, Visitor};

mod conform;
mod format;
mod report;

pub(crate) use conform::{conform, is_stand_in, stand_in};
pub(crate) use format::format;

const TOOLCHAIN_MISSING: &str =
    "the Nix toolchain is not described; run inside `nix develop`, which sets RIKKA_TOOLCHAIN";
const PROGRAMS: &str = "target/rikka";
const MANIFEST: &str = "programs.json";
const ENGINE_VARIABLE: &str = "RIKKA_CHROMIUM_PATH";
const ENGINE_USER: &str = "rikka-web";
const ENGINE_PROGRAM: &str = "chrome";

#[derive(Debug)]
pub(crate) struct Workshop {
    pub(crate) root: PathBuf,
    pub(crate) workspace: PathBuf,
    pub(crate) toolchain: Toolchain,
    pub(crate) executor: Arc<Executor>,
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

impl Workshop {
    pub(crate) fn open(description: Option<&Path>, timings: bool) -> Result<Self> {
        let begun = Instant::now();
        let (root, workspace) = folders()?;
        let toolchain = Toolchain::read(description.context(TOOLCHAIN_MISSING)?)?;
        let main = settings::main_checkout(&root);
        let folders: Vec<&Path> = std::iter::once(root.as_path())
            .chain(main.as_deref())
            .collect();
        let state = state_folder()?;
        let executor = match Place::read(&folders)? {
            Place::Local => {
                realise(&root, &toolchain.core_paths())?;
                let store = Store::open(&state, Realm::Local)?;
                Executor::Local(Local::new(store, toolchain.sandbox(), root.clone()))
            }
            Place::Remote { jobs } => {
                let key = settings::buildbuddy_key(&folders)?;
                let store = Store::open(&state, Realm::Remote)?;
                Executor::Remote(Remote::connect(&key, toolchain.images(), store, jobs)?)
            }
        };
        realise(&root, std::slice::from_ref(&toolchain.rust))?;
        Ok(Self {
            root,
            workspace,
            toolchain,
            executor: Arc::new(executor),
            timings,
            begun,
        })
    }

    fn cargo(&self) -> Cargo<'_> {
        Cargo {
            toolchain: &self.toolchain,
            root: &self.root,
            workspace: &self.workspace,
            store: self.executor.store(),
        }
    }

    fn metadata(&self) -> Result<Metadata> {
        let cargo = self.cargo();
        cargo.metadata(&cargo.state()?)
    }

    async fn work(
        &self,
        goal: &Goal,
        variant: &Variant,
        packages: &[String],
        options: &TestOptions,
    ) -> Result<(Engine, Built)> {
        if self.executor.is_local() {
            if variant.platform == Platform::Windows {
                realise(&self.root, &self.toolchain.cross_paths())?;
            }
            if matches!(goal, Goal::Test { .. }) {
                realise(&self.root, &self.toolchain.graphics_paths())?;
            }
        } else if options.system_gpu {
            bail!("BuildBuddy cannot use this machine's GPU; turn remote builds off to test on it");
        }
        if matches!(goal, Goal::Test { .. }) {
            realise(&self.root, &[self.toolchain.hrtf.clone().into()])?;
        }
        let mut retried = false;
        loop {
            let plan = Plan::new(&self.cargo(), goal, variant.clone(), packages)?;
            let engine = Engine::new(plan, self.toolchain.clone(), self.executor.clone())?;
            let built = engine.run(goal, options).await?;
            if built.lost_inputs.is_some() {
                self.executor.store().forget_remote()?;
            }
            match &built.lost_inputs {
                Some(_) if !retried => {
                    eprintln!("BuildBuddy dropped files of an earlier build; building them again");
                    retried = true;
                    continue;
                }
                Some(error) => eprintln!("error: {error:#}"),
                None => {}
            }
            report::summarize(&built, &self.executor, self.begun, self.timings);
            if let Some(swept) = self.executor.store().sweep_daily()? {
                report::swept(&swept);
            }
            return Ok((engine, built));
        }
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
    let (engine, built) = shop
        .work(&goal, &variant, &owners, &TestOptions::default())
        .await?;
    if built.failures > 0 {
        return Ok(false);
    }
    if let Some(out) = out {
        let placed = place_programs(shop, &engine, &built, &variant, out).await?;
        let path = out.join(MANIFEST);
        std::fs::write(&path, serde_json::to_vec_pretty(&placed)?)
            .with_context(|| format!("failed to write {}", path.display()))?;
    }
    Ok(true)
}

pub(crate) async fn check(shop: &Workshop, packages: &[String], variant: Variant) -> Result<bool> {
    let formatted = format(shop, true)?;
    let violations = violations(&shop.metadata()?);
    for violation in &violations {
        eprintln!("error: {violation}");
    }
    let (_, built) = shop
        .work(&Goal::Check, &variant, packages, &TestOptions::default())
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
    let (_, built) = shop.work(&goal, &variant, packages, &options).await?;
    if let Some(path) = &tests.junit {
        std::fs::write(path, report::junit(&built.tests))
            .with_context(|| format!("failed to write {}", path.display()))?;
    }
    Ok(built.failures == 0)
}

pub(crate) async fn document(shop: &Workshop, packages: &[String]) -> Result<bool> {
    let (_, built) = shop
        .work(
            &Goal::Document,
            &Variant::default(),
            packages,
            &TestOptions::default(),
        )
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
    let (engine, built) = shop
        .work(&goal, &variant, &owners, &TestOptions::default())
        .await?;
    if built.failures > 0 {
        return Ok(false);
    }
    let folder = shop.workspace.join(PROGRAMS).join(match variant.release {
        true => "release",
        false => "dev",
    });
    place_programs(shop, &engine, &built, &variant, &folder).await?;

    let mut command = Command::new(folder.join(program));
    command.args(arguments).envs(shop.toolchain.shipped());
    let uses_engine = engine
        .plan()
        .units
        .iter()
        .enumerate()
        .any(|(index, _)| engine.plan().placed(index).name == ENGINE_USER);
    if uses_engine && std::env::var_os(ENGINE_VARIABLE).is_none() {
        let place = shop.workspace.join(PROGRAMS).join("chromium");
        place_engine(shop, engine.plan(), &place).await?;
        command.env(ENGINE_VARIABLE, place);
    }
    let shipped: Vec<PathBuf> = shop
        .toolchain
        .shipped()
        .iter()
        .flat_map(|(_, path)| store_paths(path.as_bytes()))
        .collect();
    realise(&shop.root, &shipped)?;
    Err(command.exec()).with_context(|| format!("failed to start {program}"))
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
    let plan = Plan::new(
        &shop.cargo(),
        &Goal::Build {
            programs: Vec::new(),
        },
        Variant::default(),
        &[ENGINE_USER.to_owned()],
    )?;
    place_engine(shop, &plan, out).await?;
    Ok(true)
}

pub(crate) fn clean(shop: &Workshop, all: bool) -> Result<bool> {
    if all {
        remove(&state_folder()?)?;
    } else {
        report::swept(&shop.executor.store().sweep(0)?);
    }
    remove(&shop.workspace.join(PROGRAMS))?;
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
    realise(&shop.root, &named)?;
    Ok(placed)
}

async fn place_engine(shop: &Workshop, plan: &Plan, out: &Path) -> Result<()> {
    let folder = launcher(plan, &shop.toolchain, &shop.executor).await?;
    let stamp = out.join(".digest");
    let digest = folder.digest.to_string();
    if std::fs::read_to_string(&stamp).is_ok_and(|placed| placed == digest) {
        return Ok(());
    }
    remove(out)?;
    let mut files = Listed::default();
    files.walk(&folder)?;
    for (path, file) in &files.found {
        shop.executor.place(file, &out.join(path)).await?;
    }
    let program = std::fs::read(out.join("engine").join(ENGINE_PROGRAM))?;
    let mut named = store_paths(&program);
    named.extend(store_paths(&std::fs::read(out.join(ENGINE_PROGRAM))?));
    realise(&shop.root, &named)?;
    std::fs::write(&stamp, digest).with_context(|| format!("failed to write {}", stamp.display()))
}

#[derive(Default)]
struct Listed {
    folder: Vec<String>,
    found: Vec<(PathBuf, File)>,
}

impl Listed {
    fn walk(&mut self, folder: &Folder) -> Result<()> {
        folder.visit(self)
    }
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
