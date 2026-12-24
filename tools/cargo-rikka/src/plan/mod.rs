use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, bail};

use crate::store::Store;
use crate::toolchain::{Linkage, Toolchain};
use crate::tree::{Blobs, File, Folder};

mod cargo;
mod directives;
mod layers;
mod sources;

pub(crate) use cargo::{
    Archive, Cargo, DeclaredTest, Metadata, Mode, Package, Platform, RequirementKind, Unit,
    lint_flags,
};
pub use directives::Directives;
pub(crate) use layers::violations;
pub(crate) use sources::Sources;
use sources::unchanging_folder;

const REGISTRY: &str = "registry";
const TEST_FOLDERS: [&str; 3] = ["tests", "benches", "examples"];
pub(crate) const HRTF: &str = "shipped/hrtf";
const SOURCE_FOLDER: &str = "src";

#[derive(Clone, Debug)]
pub(crate) struct Variant {
    pub(crate) release: bool,
    pub(crate) linkage: Linkage,
    pub(crate) platform: Platform,
    pub(crate) version: Option<String>,
    pub(crate) features: Vec<String>,
}

impl Default for Variant {
    fn default() -> Self {
        Self {
            release: false,
            linkage: Linkage::Session,
            platform: Platform::Linux,
            version: None,
            features: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Goal {
    Build { programs: Vec<String> },
    Check,
    Test { compile_only: bool },
    Document,
}

#[derive(Debug)]
pub(crate) struct Plan {
    pub(crate) units: Vec<Unit>,
    pub(crate) roots: Vec<usize>,
    pub(crate) order: Vec<usize>,
    pub(crate) ids: Vec<String>,
    pub(crate) closures: Vec<Vec<usize>>,
    pub(crate) objects: HashSet<usize>,
    pub(crate) bitcode_only: HashSet<usize>,
    pub(crate) hrtf: Option<Arc<Folder>>,
    pub(crate) variant: Variant,
    pub(crate) lints: Vec<String>,
    pub(crate) metadata: Arc<Metadata>,
    pub(crate) root: PathBuf,
    packages: HashMap<String, Placed>,
}

#[derive(Debug)]
pub(crate) struct Placed {
    pub(crate) name: String,
    pub(crate) index: usize,
    pub(crate) folder: String,
    pub(crate) member: bool,
    pub(crate) code: Arc<Folder>,
    pub(crate) tests: Option<Arc<Folder>>,
    pub(crate) borrowed: Vec<Borrowed>,
    pub(crate) borrowed_by_test: HashMap<String, Vec<Borrowed>>,
}

#[derive(Clone, Debug)]
pub(crate) struct Borrowed {
    pub(crate) path: String,
    pub(crate) node: Node,
}

#[derive(Clone, Debug)]
pub(crate) enum Node {
    File(File, Arc<Folder>),
    Folder(Arc<Folder>),
}

impl Goal {
    pub(crate) fn runs_tests(&self) -> bool {
        matches!(
            self,
            Self::Test {
                compile_only: false
            }
        )
    }

    fn command(
        &self,
        variant: &Variant,
        toolchain: &Toolchain,
        selected: &[String],
        metadata: &Metadata,
    ) -> Vec<String> {
        let mut command: Vec<String> = match self {
            Self::Build { programs } => std::iter::once("build".to_owned())
                .chain(programs.iter().map(|program| format!("--bin={program}")))
                .collect(),
            Self::Check => {
                let tests: &[&str] = match variant.platform {
                    Platform::Linux => &["--tests", "--benches"],
                    Platform::Windows => &[],
                };
                std::iter::once("build")
                    .chain(has_library(metadata, selected).then_some("--lib"))
                    .chain(["--bins"])
                    .chain(tests.iter().copied())
                    .map(str::to_owned)
                    .collect()
            }
            Self::Test { .. } => ["test", "--no-run", "--tests"].map(str::to_owned).to_vec(),
            Self::Document => vec!["build".to_owned(), "--lib".to_owned()],
        };
        command.extend(
            selected
                .iter()
                .map(|package| format!("--package={package}")),
        );
        if variant.release {
            command.push("--release".to_owned());
        }
        if variant.platform == Platform::Windows {
            command.push(format!("--target={}", toolchain.windows.target));
        }
        if !variant.features.is_empty() {
            command.push(format!("--features={}", variant.features.join(",")));
        }
        command
    }
}

fn has_library(metadata: &Metadata, selected: &[String]) -> bool {
    metadata
        .packages
        .iter()
        .filter(|package| metadata.workspace_members.contains(&package.id))
        .filter(|package| selected.contains(&package.name))
        .any(|package| package.targets.iter().any(|target| target.is_library()))
}

pub(crate) fn select(
    metadata: &Metadata,
    asked: &[String],
    platform: Platform,
) -> Result<Vec<String>> {
    let members: HashSet<&str> = metadata
        .workspace_members
        .iter()
        .map(String::as_str)
        .collect();
    let packages: HashMap<&str, &Package> = metadata
        .packages
        .iter()
        .filter(|package| members.contains(package.id.as_str()))
        .map(|package| (package.name.as_str(), package))
        .collect();
    if !asked.is_empty() {
        for name in asked {
            if !packages.contains_key(name.as_str()) {
                bail!("the workspace has no package {name}");
            }
        }
        return Ok(asked.to_vec());
    }
    let mut runs = HashMap::new();
    let mut selected: Vec<String> = packages
        .keys()
        .filter(|name| runs_on(name, &packages, platform, &mut runs))
        .map(|name| (*name).to_owned())
        .collect();
    selected.sort();
    Ok(selected)
}

fn runs_on<'a>(
    name: &'a str,
    packages: &HashMap<&'a str, &'a Package>,
    platform: Platform,
    known: &mut HashMap<&'a str, bool>,
) -> bool {
    if let Some(&runs) = known.get(name) {
        return runs;
    }
    let Some(package) = packages.get(name) else {
        return true;
    };
    known.insert(name, true);
    let runs = package.runs_on(platform)
        && package
            .dependencies
            .iter()
            .filter(|dependency| dependency.kind.is_none() && dependency.applies_to(platform))
            .all(|dependency| runs_on(&dependency.name, packages, platform, known));
    known.insert(name, runs);
    runs
}

pub(crate) fn owners(metadata: &Metadata, programs: &[String]) -> Result<Vec<String>> {
    let mut owners = BTreeSet::new();
    for program in programs {
        let owner = metadata
            .packages
            .iter()
            .filter(|package| metadata.workspace_members.contains(&package.id))
            .find(|package| {
                package
                    .targets
                    .iter()
                    .any(|target| target.is("bin") && target.name == *program)
            })
            .with_context(|| format!("the workspace has no program {program}"))?;
        owners.insert(owner.name.clone());
    }
    Ok(owners.into_iter().collect())
}

impl Plan {
    pub(crate) fn new(
        cargo: &Cargo<'_>,
        goal: &Goal,
        variant: Variant,
        asked: &[String],
    ) -> Result<Self> {
        let toolchain = cargo.toolchain;
        let state = cargo.state()?;
        let metadata = Arc::new(cargo.metadata(&state)?);
        let selected = select(&metadata, asked, variant.platform)?;
        let command = goal.command(&variant, toolchain, &selected, &metadata);
        let graph = cargo.unit_graph(&state, &command)?;
        let units = graph.units;
        let roots: Vec<usize> = graph
            .roots
            .into_iter()
            .filter(|&root| {
                let unit = &units[root];
                unit.mode != Mode::Test || unit.target.is("test") || unit.target.is("bench")
            })
            .collect();
        let order = order(&units, &roots)?;
        let packages = place_packages(&metadata, &units, cargo)?;
        let mut plan = Self {
            ids: vec![String::new(); units.len()],
            closures: vec![Vec::new(); units.len()],
            objects: HashSet::new(),
            bitcode_only: HashSet::new(),
            hrtf: match goal.runs_tests() {
                true => Some(Arc::new(unchanging_folder(
                    cargo.store,
                    Path::new(&toolchain.hrtf),
                    HRTF,
                )?)),
                false => None,
            },
            roots,
            lints: lint_flags(cargo.workspace)?,
            units,
            order,
            variant,
            metadata,
            root: cargo.root.to_owned(),
            packages,
        };
        for index in plan.order.clone() {
            plan.ids[index] = plan.identify(index, toolchain)?;
            plan.closures[index] = plan.close(index);
        }
        plan.demand(goal);
        Ok(plan)
    }

    pub(crate) fn placed(&self, index: usize) -> &Placed {
        &self.packages[&self.units[index].pkg_id]
    }

    pub(crate) fn package(&self, index: usize) -> &Package {
        &self.metadata.packages[self.placed(index).index]
    }

    pub(crate) fn sources(&self) -> Blobs {
        self.packages
            .values()
            .flat_map(|placed| {
                let borrowed = placed
                    .borrowed
                    .iter()
                    .chain(placed.borrowed_by_test.values().flatten())
                    .map(|borrowed| match &borrowed.node {
                        Node::File(_, folder) | Node::Folder(folder) => folder,
                    });
                [Some(&placed.code), placed.tests.as_ref()]
                    .into_iter()
                    .flatten()
                    .chain(borrowed)
            })
            .flat_map(|folder| folder.blobs.clone())
            .collect()
    }

    pub(crate) fn reached(&self, index: usize) -> Vec<&str> {
        let mut names: BTreeSet<&str> = self.closures[index]
            .iter()
            .map(|&unit| self.placed(unit))
            .filter(|placed| placed.member)
            .map(|placed| placed.name.as_str())
            .collect();
        names.insert(&self.placed(index).name);
        names.into_iter().collect()
    }

    pub(crate) fn is_linkable(&self, index: usize) -> bool {
        let unit = &self.units[index];
        unit.target.is_library() && unit.mode == Mode::Build
    }

    pub(crate) fn is_for_windows(&self, index: usize) -> bool {
        self.units[index].platform.is_some()
    }

    pub(crate) fn script_run(&self, index: usize) -> Option<usize> {
        self.units[index]
            .dependencies
            .iter()
            .map(|dependency| dependency.index)
            .find(|&dependency| self.units[dependency].mode == Mode::RunCustomBuild)
    }

    pub(crate) fn declared_test(&self, index: usize) -> DeclaredTest {
        self.package(index)
            .declared()
            .test
            .remove(&self.units[index].target.name)
            .unwrap_or_default()
    }

    fn demand(&mut self, goal: &Goal) {
        let links = |unit: &Unit| unit.target.runs_at_build() || !unit.target.is_library();
        let mut wanted = HashSet::new();
        let builds_roots = !matches!(goal, Goal::Check | Goal::Document);
        for &index in &self.order {
            let unit = &self.units[index];
            let is_root = self.roots.contains(&index);
            if unit.mode == Mode::RunCustomBuild || is_root && !builds_roots {
                continue;
            }
            if links(unit) {
                wanted.extend(&self.closures[index]);
            } else if is_root {
                wanted.insert(index);
            }
        }
        let mut finals: HashSet<usize> = HashSet::new();
        let mut others: HashSet<usize> = HashSet::new();
        for &index in &self.order {
            let unit = &self.units[index];
            let is_host = unit.target.runs_at_build();
            if unit.mode == Mode::RunCustomBuild || !links(unit) {
                continue;
            }
            match !is_host && unit.profile.has_lto() {
                true => finals.extend(&self.closures[index]),
                false => others.extend(&self.closures[index]),
            }
        }
        finals.retain(|index| {
            !others.contains(index)
                && !self.roots.contains(index)
                && !self.units[*index].target.is_proc_macro()
        });
        self.objects = wanted;
        self.bitcode_only = finals;
    }

    fn identify(&self, index: usize, toolchain: &Toolchain) -> Result<String> {
        let unit = &self.units[index];
        let placed = self
            .packages
            .get(&unit.pkg_id)
            .with_context(|| format!("cargo metadata lacks {}", unit.pkg_id))?;
        let package = &self.metadata.packages[placed.index];
        let mut hasher = blake3::Hasher::new();
        let mut add = |text: &str| {
            hasher.update(&(text.len() as u64).to_le_bytes());
            hasher.update(text.as_bytes());
        };
        add(&toolchain.rust.to_string_lossy());
        add(&package.name);
        add(&package.version);
        add(&placed.folder);
        add(&unit.target.name);
        add(&unit.target.kind.join(","));
        add(&format!("{:?}", unit.profile));
        add(&format!("{:?}", unit.mode));
        add(unit.platform.as_deref().unwrap_or_default());
        unit.features.iter().for_each(|feature| add(feature));
        for dependency in &unit.dependencies {
            add(&self.ids[dependency.index]);
        }
        Ok(hasher.finalize().to_hex()[..16].to_owned())
    }

    fn close(&self, index: usize) -> Vec<usize> {
        let mut found = BTreeSet::new();
        for dependency in &self.units[index].dependencies {
            let dependency = dependency.index;
            if !self.is_linkable(dependency) {
                continue;
            }
            found.insert(dependency);
            if !self.units[dependency].target.is_proc_macro() {
                found.extend(&self.closures[dependency]);
            }
        }
        found.into_iter().collect()
    }
}

fn order(units: &[Unit], roots: &[usize]) -> Result<Vec<usize>> {
    let mut reached = HashSet::new();
    let mut waiting = roots.to_vec();
    while let Some(index) = waiting.pop() {
        if reached.insert(index) {
            let dependencies = units[index].dependencies.iter();
            waiting.extend(dependencies.map(|dependency| dependency.index));
        }
    }
    let mut remaining: Vec<usize> = units.iter().map(|unit| unit.dependencies.len()).collect();
    let mut dependents = vec![Vec::new(); units.len()];
    for (index, unit) in units.iter().enumerate() {
        for dependency in &unit.dependencies {
            dependents[dependency.index].push(index);
        }
    }
    let mut ready: Vec<usize> = (0..units.len())
        .filter(|&index| remaining[index] == 0)
        .collect();
    let mut order = Vec::with_capacity(units.len());
    while let Some(index) = ready.pop() {
        order.push(index);
        for &dependent in &dependents[index] {
            remaining[dependent] -= 1;
            if remaining[dependent] == 0 {
                ready.push(dependent);
            }
        }
    }
    if order.len() != units.len() {
        bail!("cargo planned a cycle");
    }
    order.retain(|index| reached.contains(index));
    Ok(order)
}

fn place_packages(
    metadata: &Metadata,
    units: &[Unit],
    cargo: &Cargo<'_>,
) -> Result<HashMap<String, Placed>> {
    let needed: HashSet<&str> = units.iter().map(|unit| unit.pkg_id.as_str()).collect();
    let tested: HashSet<&str> = units
        .iter()
        .filter(|unit| unit.mode == Mode::Test || unit.target.is("bench"))
        .map(|unit| unit.pkg_id.as_str())
        .collect();
    let wanted: Vec<(usize, &Package)> = metadata
        .packages
        .iter()
        .enumerate()
        .filter(|(_, package)| needed.contains(package.id.as_str()))
        .collect();
    let threads = std::thread::available_parallelism().map_or(4, usize::from);
    let sources = Sources::open(cargo.store, cargo.root)?;
    let mut packages = HashMap::with_capacity(wanted.len());
    std::thread::scope(|scope| -> Result<()> {
        let readers: Vec<_> = wanted
            .chunks(wanted.len().div_ceil(threads).max(1))
            .map(|share| {
                let (tested, sources) = (&tested, &sources);
                scope.spawn(move || {
                    share
                        .iter()
                        .map(|&(index, package)| {
                            let id = package.id.as_str();
                            let placed = place(
                                index,
                                package,
                                cargo.root,
                                package.is_ours(),
                                tested.contains(id),
                                cargo.store,
                                sources,
                            )?;
                            Ok((id.to_owned(), placed))
                        })
                        .collect::<Result<Vec<_>>>()
                })
            })
            .collect();
        for reader in readers {
            packages.extend(reader.join().expect("a source reader panicked")?);
        }
        Ok(())
    })?;
    sources.close()?;
    Ok(packages)
}

fn place(
    index: usize,
    package: &Package,
    workspace: &Path,
    member: bool,
    tested: bool,
    store: &Store,
    sources: &Sources<'_>,
) -> Result<Placed> {
    let root = package.root()?;
    if !member {
        let folder = format!("{REGISTRY}/{}-{}", package.name, package.version);
        return Ok(Placed {
            name: package.name.clone(),
            index,
            code: Arc::new(unchanging_folder(store, root, &folder)?),
            folder,
            member,
            tests: None,
            borrowed: Vec::new(),
            borrowed_by_test: HashMap::new(),
        });
    }
    let folder = root
        .strip_prefix(workspace)
        .with_context(|| format!("{} lies outside the workspace", root.display()))?
        .to_string_lossy()
        .into_owned();
    let is_other_package = |path: &Path| path.join("Cargo.toml").exists();
    let test_folders: Vec<PathBuf> = TEST_FOLDERS
        .iter()
        .map(|folder| root.join(folder))
        .filter(|folder| {
            !package.targets.iter().any(|target| {
                (target.is_library() || target.is("bin")) && target.src_path.starts_with(folder)
            })
        })
        .collect();
    let code = sources.folder(root, &|path| {
        test_folders.iter().any(|skipped| path == skipped) || is_other_package(path)
    })?;
    let tests = match tested {
        true => Some(Arc::new(sources.folder(root, &|path| {
            path == root.join(SOURCE_FOLDER) || is_other_package(path)
        })?)),
        false => None,
    };
    let declared = package.declared();
    let borrow_all = |paths: &[String]| -> Result<Vec<Borrowed>> {
        paths
            .iter()
            .map(|path| borrow(workspace, path, sources))
            .collect()
    };
    let borrowed_by_test = match tested {
        true => declared
            .test
            .iter()
            .map(|(name, test)| Ok((name.clone(), borrow_all(&test.inputs)?)))
            .collect::<Result<_>>()?,
        false => HashMap::new(),
    };
    Ok(Placed {
        name: package.name.clone(),
        index,
        folder,
        member,
        code: Arc::new(code),
        tests,
        borrowed: borrow_all(&declared.inputs)?,
        borrowed_by_test,
    })
}

fn borrow(workspace: &Path, path: &str, sources: &Sources<'_>) -> Result<Borrowed> {
    let source = workspace.join(path);
    let node = match source.is_dir() {
        true => Node::Folder(Arc::new(sources.folder(&source, &|_| false)?)),
        false => {
            let mut blobs = Blobs::new();
            let file = sources
                .file(&source, &mut blobs)
                .with_context(|| format!("failed to read the declared input {path}"))?;
            Node::File(
                file,
                Arc::new(Folder {
                    digest: file.digest,
                    blobs,
                }),
            )
        }
    };
    Ok(Borrowed {
        path: path.to_owned(),
        node,
    })
}
