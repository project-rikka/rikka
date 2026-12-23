use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result, bail};

use crate::cargo::{Metadata, Mode, Package, Unit, UnitGraph};
use crate::toolchain::Toolchain;
use crate::tree::{Blobs, Folder, read_file};

const REGISTRY: &str = "registry";
const TEST_FOLDERS: [&str; 3] = ["tests", "benches", "examples"];

#[derive(Debug)]
pub(crate) struct Plan {
    pub(crate) units: Vec<Unit>,
    pub(crate) roots: Vec<usize>,
    pub(crate) order: Vec<usize>,
    pub(crate) ids: Vec<String>,
    pub(crate) closures: Vec<Vec<usize>>,
    packages: HashMap<String, Placed>,
}

#[derive(Debug)]
pub(crate) struct Placed {
    pub(crate) package: Package,
    pub(crate) folder: String,
    pub(crate) member: bool,
    pub(crate) code: Arc<Folder>,
    pub(crate) tests: Option<Arc<Folder>>,
    pub(crate) borrowed: Vec<Borrowed>,
    pub(crate) build_shards: Option<usize>,
}

#[derive(Clone, Debug)]
pub(crate) struct Borrowed {
    pub(crate) path: String,
    pub(crate) node: Node,
}

#[derive(Clone, Debug)]
pub(crate) enum Node {
    File(crate::tree::File, Arc<Folder>),
    Folder(Arc<Folder>),
}

impl Plan {
    pub(crate) fn new(metadata: Metadata, graph: UnitGraph, toolchain: &Toolchain) -> Result<Self> {
        let UnitGraph { units, roots } = graph;
        let order = order(&units)?;
        let mut packages = HashMap::new();
        let needed: HashSet<&str> = units.iter().map(|unit| unit.pkg_id.as_str()).collect();
        let tested: HashSet<&str> = units
            .iter()
            .filter(|unit| unit.mode == Mode::Test)
            .map(|unit| unit.pkg_id.as_str())
            .collect();
        let members: HashSet<String> = metadata.workspace_members.into_iter().collect();
        let workspace = metadata.workspace_root;
        let wanted: Vec<Package> = metadata
            .packages
            .into_iter()
            .filter(|package| needed.contains(package.id.as_str()))
            .collect();
        let threads = std::thread::available_parallelism().map_or(4, usize::from);
        let share = wanted.len().div_ceil(threads).max(1);
        let mut wanted = wanted.into_iter();
        std::thread::scope(|scope| -> Result<()> {
            let mut readers = Vec::new();
            loop {
                let chunk: Vec<Package> = wanted.by_ref().take(share).collect();
                if chunk.is_empty() {
                    break;
                }
                let (workspace, members, tested) = (&workspace, &members, &tested);
                readers.push(scope.spawn(move || {
                    chunk
                        .into_iter()
                        .map(|package| {
                            let member = members.contains(&package.id);
                            let is_tested = tested.contains(package.id.as_str());
                            place(package, workspace, member, is_tested)
                        })
                        .collect::<Result<Vec<Placed>>>()
                }));
            }
            for reader in readers {
                for placed in reader.join().expect("a source reader panicked")? {
                    packages.insert(placed.package.id.clone(), placed);
                }
            }
            Ok(())
        })?;
        let mut plan = Self {
            ids: vec![String::new(); units.len()],
            closures: vec![Vec::new(); units.len()],
            units,
            roots,
            order,
            packages,
        };
        for index in plan.order.clone() {
            plan.ids[index] = plan.identify(index, toolchain)?;
            plan.closures[index] = plan.close(index);
        }
        Ok(plan)
    }

    pub(crate) fn placed(&self, index: usize) -> &Placed {
        &self.packages[&self.units[index].pkg_id]
    }

    pub(crate) fn sources(&self) -> Blobs {
        self.packages
            .values()
            .flat_map(|placed| {
                [Some(&placed.code), placed.tests.as_ref()]
                    .into_iter()
                    .flatten()
                    .chain(placed.borrowed.iter().map(|borrowed| match &borrowed.node {
                        Node::File(_, folder) | Node::Folder(folder) => folder,
                    }))
            })
            .flat_map(|folder| folder.blobs.clone())
            .collect()
    }

    pub(crate) fn is_linkable(&self, index: usize) -> bool {
        let unit = &self.units[index];
        unit.target.is_library() && matches!(unit.mode, Mode::Build | Mode::Check)
    }

    pub(crate) fn script_run(&self, index: usize) -> Option<usize> {
        self.units[index]
            .dependencies
            .iter()
            .map(|dependency| dependency.index)
            .find(|&dependency| self.units[dependency].mode == Mode::RunCustomBuild)
    }

    fn identify(&self, index: usize, toolchain: &Toolchain) -> Result<String> {
        let unit = &self.units[index];
        let placed = self
            .packages
            .get(&unit.pkg_id)
            .with_context(|| format!("cargo metadata lacks {}", unit.pkg_id))?;
        let mut hasher = blake3::Hasher::new();
        let mut add = |text: &str| {
            hasher.update(&(text.len() as u64).to_le_bytes());
            hasher.update(text.as_bytes());
        };
        add(&toolchain.rust.to_string_lossy());
        add(&placed.package.name);
        add(&placed.package.version);
        add(&unit.target.name);
        add(&format!("{:?}", unit.target.kind));
        add(&format!("{:?}", unit.profile));
        add(&format!("{:?}", unit.mode));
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

fn order(units: &[Unit]) -> Result<Vec<usize>> {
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
    Ok(order)
}

fn place(package: Package, workspace: &Path, member: bool, tested: bool) -> Result<Placed> {
    let root = package.root()?.to_owned();
    let folder = match root.strip_prefix(workspace) {
        Ok(folder) => folder.to_string_lossy().into_owned(),
        Err(_) => format!("{REGISTRY}/{}-{}", package.name, package.version),
    };
    let is_other_package = |path: &Path| path.join("Cargo.toml").exists();
    let code = Folder::read(&root, |path| {
        member
            && (is_other_package(path)
                || TEST_FOLDERS
                    .iter()
                    .any(|skipped| path == root.join(skipped)))
    })?;
    let tests = match tested {
        true => Some(Arc::new(Folder::read(&root, |path| {
            is_other_package(path) || path == root.join("src")
        })?)),
        false => None,
    };
    let declared = package.declared();
    let build_shards = declared.build_shards;
    let mut paths = declared.inputs;
    if tested {
        paths.extend(declared.test.into_values().flat_map(|test| test.inputs));
    }
    paths.sort();
    paths.dedup();
    let borrowed = paths
        .into_iter()
        .map(|path| borrow(workspace, path))
        .collect::<Result<_>>()?;
    Ok(Placed {
        package,
        folder,
        member,
        code: Arc::new(code),
        tests,
        borrowed,
        build_shards,
    })
}

fn borrow(workspace: &Path, path: String) -> Result<Borrowed> {
    let source = workspace.join(&path);
    let metadata = std::fs::metadata(&source)
        .with_context(|| format!("failed to inspect the declared input {path}"))?;
    let node = match metadata.is_dir() {
        true => Node::Folder(Arc::new(Folder::read(&source, |_| false)?)),
        false => {
            let mut blobs = Blobs::new();
            let file = read_file(&source, &metadata, &mut blobs)?;
            Node::File(
                file,
                Arc::new(Folder {
                    digest: file.digest,
                    blobs,
                }),
            )
        }
    };
    Ok(Borrowed { path, node })
}
