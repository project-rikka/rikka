use std::collections::BTreeSet;
use std::fmt;
use std::future::Future;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow};
use futures_util::FutureExt;
use futures_util::future::{BoxFuture, Shared, try_join_all};
use tokio::sync::oneshot;

use crate::actions::rustc::{self, Artifact, Emit, Inputs, ScriptRun};
use crate::actions::script::{self, Cfg, Part, Script};
use crate::actions::tests::{self, Outcome, Suite};
use crate::actions::{Action, chromium, steady};
use crate::diagnostics::{self, Unused};
use crate::executor::{Executor, Finished, LostBlobs, Origin};
use crate::plan::{Archive, Directives, Goal, Mode, Plan};
use crate::progress::{self, Progress};
use crate::toolchain::{LINUX, Toolchain};
use crate::tree::{File, Folder};

#[derive(Clone, Debug)]
pub(crate) enum Halt {
    Failed(Arc<anyhow::Error>),
    Blocked,
}

impl fmt::Display for Halt {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Failed(error) => write!(formatter, "{error:#}"),
            Self::Blocked => formatter.write_str("a dependency failed"),
        }
    }
}

type Pending<T> = Shared<BoxFuture<'static, Result<T, Halt>>>;

#[derive(Clone, Debug)]
pub(crate) struct Step {
    pub(crate) label: String,
    pub(crate) origin: Origin,
    pub(crate) started: Duration,
    pub(crate) ended: Duration,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct TestOptions {
    pub(crate) arguments: Vec<String>,
    pub(crate) large: bool,
    pub(crate) system_gpu: bool,
    pub(crate) show_output: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct Tested {
    pub(crate) label: String,
    pub(crate) outcomes: Vec<Outcome>,
}

#[derive(Debug, Default)]
pub(crate) struct Built {
    pub(crate) artifacts: Vec<(usize, Artifact)>,
    pub(crate) tests: Vec<Tested>,
    pub(crate) unused: Vec<String>,
    pub(crate) steps: Vec<Step>,
    pub(crate) failures: usize,
    pub(crate) lost: Option<LostBlobs>,
}

#[derive(Debug)]
struct Shop {
    plan: Plan,
    toolchain: Toolchain,
    linux: Cfg,
    windows: Cfg,
    executor: Arc<Executor>,
    progress: Progress,
    steady: OnceLock<File>,
    begun: Instant,
    steps: Mutex<Vec<Step>>,
}

#[derive(Default)]
struct Nodes {
    interface: Option<Pending<Artifact>>,
    object: Option<Pending<Artifact>>,
    script: Option<Pending<ScriptRun>>,
}

#[derive(Debug)]
pub(crate) struct Engine {
    shop: Arc<Shop>,
}

impl Engine {
    pub(crate) fn new(plan: Plan, toolchain: Toolchain, executor: Arc<Executor>) -> Result<Self> {
        Ok(Self {
            shop: Arc::new(Shop {
                linux: toolchain.target_cfg(LINUX)?,
                windows: toolchain.target_cfg(&toolchain.windows.target)?,
                plan,
                toolchain,
                executor,
                progress: Progress::new(),
                steady: OnceLock::new(),
                begun: Instant::now(),
                steps: Mutex::new(Vec::new()),
            }),
        })
    }

    pub(crate) fn plan(&self) -> &Plan {
        &self.shop.plan
    }

    pub(crate) async fn run(&self, goal: &Goal, options: &TestOptions) -> Result<Built> {
        let shop = &self.shop;
        shop.executor.provide(&shop.plan.sources()).await?;
        shop.prepare_steady().await?;
        let mut nodes: Vec<Nodes> = Vec::new();
        nodes.resize_with(shop.plan.units.len(), Nodes::default);
        for &index in &shop.plan.order {
            nodes[index] = match goal {
                Goal::Check | Goal::Document if self.is_leaf(index) => Nodes::default(),
                _ => self.start(index, &nodes),
            };
        }
        let mut built = Built::default();
        match goal {
            Goal::Check => self.lint(&nodes, &mut built).await,
            Goal::Document => self.document(&nodes, &mut built).await,
            Goal::Test {
                compile_only: false,
            } => self.test(&nodes, options, &mut built).await?,
            Goal::Test { compile_only: true } | Goal::Build { .. } | Goal::Bench { .. } => {
                for &root in &shop.plan.roots {
                    let pending = nodes[root]
                        .object
                        .clone()
                        .context("cargo asked for a target that produces nothing")?;
                    match pending.await {
                        Ok(artifact) => built.artifacts.push((root, artifact)),
                        Err(halt) => built.fail(&halt),
                    }
                }
            }
        }
        shop.progress.finish();
        built.steps = std::mem::take(&mut *shop.steps());
        Ok(built)
    }

    fn is_leaf(&self, index: usize) -> bool {
        let unit = &self.shop.plan.units[index];
        self.shop.plan.roots.contains(&index)
            && unit.mode != Mode::RunCustomBuild
            && !unit.target.is_library()
    }

    async fn lint(&self, nodes: &[Nodes], built: &mut Built) {
        let shop = &self.shop;
        let mut unused = Unused::default();
        let mut pending = Vec::new();
        for &root in &shop.plan.roots {
            if !shop.plan.placed(root).member {
                continue;
            }
            let (interfaces, _, script, _) = self.dependencies(root, nodes);
            let shop = shop.clone();
            pending.push((
                root,
                spawn(async move {
                    let inputs = Inputs {
                        interfaces: gather(interfaces).await?,
                        script: gather_one(script).await?,
                        ..Inputs::default()
                    };
                    let action = shop.compilation(root, Emit::Lint, &inputs)?;
                    let finished = shop.perform(&action).await.map_err(failed)?;
                    let lint = diagnostics::read(&finished.stderr);
                    if finished.exit_code != 0 || !lint.shown.is_empty() {
                        progress::print(&lint.shown);
                    }
                    match finished.exit_code {
                        0 => Ok(lint.unused),
                        _ => Err(failed(anyhow!("{} failed", action.label))),
                    }
                }),
            ));
        }
        for (root, pending) in pending {
            match pending.await {
                Ok(found) => unused.add(&shop.plan, root, &found),
                Err(halt) => built.fail(&halt),
            }
        }
        if built.failures == 0 {
            built.unused = unused.report(&shop.plan);
        }
    }

    async fn document(&self, nodes: &[Nodes], built: &mut Built) {
        let shop = &self.shop;
        let mut pending = Vec::new();
        for &root in &shop.plan.roots {
            let is_public = shop.plan.placed(root).member
                && shop.plan.is_linkable(root)
                && shop.plan.package(root).declared().visibility.is_none();
            if !is_public {
                continue;
            }
            let (interfaces, _, script, _) = self.dependencies(root, nodes);
            let shop = shop.clone();
            pending.push(spawn(async move {
                let inputs = Inputs {
                    interfaces: gather(interfaces).await?,
                    script: gather_one(script).await?,
                    ..Inputs::default()
                };
                let action = shop.compilation(root, Emit::Document, &inputs)?;
                let finished = shop.perform(&action).await.map_err(failed)?;
                progress::print(&diagnostics::read(&finished.stderr).shown);
                match finished.exit_code {
                    0 => Ok(()),
                    _ => Err(failed(anyhow!("{} failed", action.label))),
                }
            }));
        }
        for pending in pending {
            if let Err(halt) = pending.await {
                built.fail(&halt);
            }
        }
    }

    async fn test(&self, nodes: &[Nodes], options: &TestOptions, built: &mut Built) -> Result<()> {
        let shop = &self.shop;
        let suites: Vec<(usize, _)> = shop
            .plan
            .roots
            .iter()
            .filter(|&&root| shop.plan.units[root].mode == Mode::Test)
            .map(|&root| (root, shop.plan.declared_test(root)))
            .filter(|(_, declared)| options.large || !declared.large)
            .collect();
        let engine = match suites.iter().any(|(_, declared)| declared.chromium) {
            true => {
                let shop = shop.clone();
                Some(spawn(async move { shop.engine().await.map_err(failed) }))
            }
            false => None,
        };
        let mut pending = Vec::new();
        for (root, declared) in suites {
            let engine = engine.clone().filter(|_| declared.chromium);
            for shard in 0..tests::shards(&declared, &options.arguments) {
                let suite = Suite {
                    index: root,
                    shard,
                    arguments: options.arguments.clone(),
                    system_gpu: options.system_gpu,
                };
                pending.push(self.start_tests(suite, nodes, engine.clone(), options.show_output));
            }
        }
        for pending in pending {
            match pending.await {
                Ok(tested) => {
                    if tested.outcomes.iter().any(|outcome| !outcome.passed()) {
                        built.failures += 1;
                    }
                    built.tests.push(tested);
                }
                Err(halt) => built.fail(&halt),
            }
        }
        Ok(())
    }

    #[expect(
        clippy::type_complexity,
        reason = "one group of inputs per kind, taken apart at once"
    )]
    fn dependencies(
        &self,
        index: usize,
        nodes: &[Nodes],
    ) -> (
        Vec<(usize, Pending<Artifact>)>,
        Vec<(usize, Pending<Artifact>)>,
        Option<Pending<ScriptRun>>,
        Vec<Pending<ScriptRun>>,
    ) {
        let plan = &self.shop.plan;
        let closure = &plan.closures[index];
        let interfaces = closure
            .iter()
            .filter_map(|&unit| Some((unit, nodes[unit].interface.clone()?)))
            .collect();
        let objects = closure
            .iter()
            .filter(|&&unit| !plan.units[unit].target.is_proc_macro())
            .filter_map(|&unit| Some((unit, nodes[unit].object.clone()?)))
            .collect();
        let script = plan
            .script_run(index)
            .and_then(|run| nodes[run].script.clone());
        let runs: BTreeSet<usize> = closure
            .iter()
            .filter_map(|&unit| plan.script_run(unit))
            .collect();
        let scripts = runs
            .into_iter()
            .filter_map(|run| nodes[run].script.clone())
            .collect();
        (interfaces, objects, script, scripts)
    }

    fn start(&self, index: usize, nodes: &[Nodes]) -> Nodes {
        let shop = &self.shop;
        let unit = &shop.plan.units[index];
        if unit.mode == Mode::RunCustomBuild {
            return Nodes {
                script: Some(self.start_script(index, nodes)),
                ..Nodes::default()
            };
        }
        let (interfaces, objects, script, scripts) = self.dependencies(index, nodes);
        if shop.plan.is_linkable(index) && !unit.target.is_proc_macro() {
            return self.start_library(index, interfaces, script);
        }
        let linked = {
            let shop = shop.clone();
            spawn(async move {
                let inputs = Inputs {
                    interfaces: gather(interfaces).await?,
                    objects: gather(objects).await?,
                    script: gather_one(script).await?,
                    scripts: try_join_all(scripts).await.map_err(blocked)?,
                };
                shop.compile(index, Emit::Linked, &inputs).await
            })
        };
        Nodes {
            interface: unit.target.is_proc_macro().then(|| linked.clone()),
            object: Some(linked),
            script: None,
        }
    }

    fn start_library(
        &self,
        index: usize,
        interfaces: Vec<(usize, Pending<Artifact>)>,
        script: Option<Pending<ScriptRun>>,
    ) -> Nodes {
        let shop = &self.shop;
        let wants_object = shop.plan.objects.contains(&index);
        let compile = |emit| {
            let (shop, interfaces, script) = (shop.clone(), interfaces.clone(), script.clone());
            spawn(async move {
                let inputs = Inputs {
                    interfaces: gather(interfaces).await?,
                    script: gather_one(script).await?,
                    ..Inputs::default()
                };
                shop.compile(index, emit, &inputs).await
            })
        };
        if !wants_object || !shop.executor.is_local() {
            return Nodes {
                interface: Some(compile(Emit::Interface)),
                object: wants_object.then(|| compile(Emit::Object)),
                script: None,
            };
        }
        let (ready, interface) = oneshot::channel();
        let shop = shop.clone();
        let object = spawn(async move {
            let inputs = Inputs {
                interfaces: gather(interfaces).await?,
                script: gather_one(script).await?,
                ..Inputs::default()
            };
            shop.compile_pipelined(index, &inputs, ready).await
        });
        let waited = object.clone();
        Nodes {
            interface: Some(spawn(async move {
                match interface.await {
                    Ok(artifact) => Ok(artifact),
                    Err(_) => Err(waited.await.err().unwrap_or(Halt::Blocked)),
                }
            })),
            object: Some(object),
            script: None,
        }
    }

    fn start_script(&self, index: usize, nodes: &[Nodes]) -> Pending<ScriptRun> {
        let shop = self.shop.clone();
        if let Some(action) = script::replacement(&shop.plan, &shop.toolchain, index) {
            return spawn(async move { shop.read_script(index, &action).await });
        }
        let unit = &shop.plan.units[index];
        let program = unit
            .dependencies
            .iter()
            .find(|dependency| {
                let dependency = &shop.plan.units[dependency.index];
                dependency.mode == Mode::Build && dependency.target.is("custom-build")
            })
            .and_then(|dependency| nodes[dependency.index].object.clone());
        let links: Vec<(String, Pending<ScriptRun>)> = unit
            .dependencies
            .iter()
            .filter_map(|dependency| {
                let run = nodes[dependency.index].script.clone()?;
                let links = shop.plan.package(dependency.index).links.clone()?;
                Some((links, run))
            })
            .collect();
        spawn(async move {
            let program = gather_one(program)
                .await?
                .context("cargo planned a script run without a script")
                .map_err(failed)?;
            let mut linked = Vec::new();
            for (name, run) in links {
                linked.push((name, run.await.map_err(blocked)?));
            }
            shop.run_script(index, &program, &linked).await
        })
    }

    fn start_tests(
        &self,
        suite: Suite,
        nodes: &[Nodes],
        engine: Option<Pending<Arc<Folder>>>,
        show_output: bool,
    ) -> Pending<Tested> {
        let shop = self.shop.clone();
        let program = nodes[suite.index].object.clone();
        let programs: Vec<(String, Pending<Artifact>)> = shop.plan.units[suite.index]
            .dependencies
            .iter()
            .filter(|dependency| shop.plan.units[dependency.index].target.is("bin"))
            .filter_map(|dependency| {
                let name = shop.plan.units[dependency.index].target.name.clone();
                Some((name, nodes[dependency.index].object.clone()?))
            })
            .collect();
        spawn(async move {
            let program = gather_one(program)
                .await?
                .context("a test was planned without its program")
                .map_err(failed)?;
            let mut beside = Vec::new();
            for (name, pending) in programs {
                beside.push((name, pending.await.map_err(blocked)?));
            }
            let engine = gather_one(engine).await?;
            shop.run_tests(&suite, &program, &beside, engine.as_ref(), show_output)
                .await
                .map_err(failed)
        })
    }
}

impl Built {
    fn fail(&mut self, halt: &Halt) {
        self.failures += 1;
        if let Halt::Failed(error) = halt
            && let Some(lost) = LostBlobs::of(error)
        {
            self.lost = Some(lost.clone());
        }
    }
}

impl Shop {
    async fn prepare_steady(&self) -> Result<()> {
        let action = steady::library(&self.toolchain)?;
        let finished = self.perform(&action).await?;
        let library = finished
            .files
            .get(steady::LIBRARY)
            .with_context(|| format!("failed to {}:\n{}", action.label, finished.stderr))?;
        self.steady.get_or_init(|| *library);
        Ok(())
    }

    fn compilation(&self, index: usize, emit: Emit, inputs: &Inputs) -> Result<Action, Halt> {
        let library = *self
            .steady
            .get()
            .expect("the library is built before any compilation");
        rustc::compile(&self.plan, &self.toolchain, index, emit, inputs)
            .and_then(|action| action.steady(library))
            .map_err(failed)
    }

    async fn compile(&self, index: usize, emit: Emit, inputs: &Inputs) -> Result<Artifact, Halt> {
        let action = self.compilation(index, emit, inputs)?;
        let finished = self.perform(&action).await.map_err(failed)?;
        self.artifact(index, emit, &action, &finished)
    }

    async fn compile_pipelined(
        &self,
        index: usize,
        inputs: &Inputs,
        ready: oneshot::Sender<Artifact>,
    ) -> Result<Artifact, Halt> {
        let interface = self.compilation(index, Emit::Interface, inputs)?;
        let object = self.compilation(index, Emit::Object, inputs)?;
        let (done, finished) = oneshot::channel();
        let started = self.begun.elapsed();
        let running = self.progress.start(&object.label);
        let hand_over = async {
            if let Ok(finished) = finished.await
                && let Ok(artifact) = self.artifact(index, Emit::Interface, &interface, &finished)
            {
                let _ = ready.send(artifact);
            }
        };
        let run = self.executor.run_pipelined(&interface, &object, done);
        let (finished, ()) = tokio::join!(run, hand_over);
        drop(running);
        let finished = finished.map_err(failed)?;
        self.record(&object, &finished, started);
        self.artifact(index, Emit::Object, &object, &finished)
    }

    fn artifact(
        &self,
        index: usize,
        emit: Emit,
        action: &Action,
        finished: &Finished,
    ) -> Result<Artifact, Halt> {
        let shown = match emit != Emit::Object || finished.exit_code != 0 {
            true => diagnostics::read(&finished.stderr).shown,
            false => String::new(),
        };
        progress::print(&shown);
        if finished.exit_code != 0 {
            return Err(failed(match shown.is_empty() {
                true => anyhow!(
                    "{} ended with {} and explained nothing: {}",
                    action.label,
                    finished.exit_code,
                    finished.stderr.trim()
                ),
                false => anyhow!("{} failed", action.label),
            }));
        }
        let path = rustc::output(&self.plan, index, emit);
        let file = finished
            .files
            .get(&path)
            .copied()
            .with_context(|| format!("{} left no {path}", action.label))
            .map_err(failed)?;
        Ok(Artifact { path, file })
    }

    async fn run_script(
        &self,
        index: usize,
        program: &Artifact,
        links: &[(String, ScriptRun)],
    ) -> Result<ScriptRun, Halt> {
        let declared = self.plan.package(index).declared();
        let mut archives = Vec::new();
        for (name, archive) in declared.archives {
            let folder = self.unpack(&name, &archive).await.map_err(failed)?;
            archives.push((name, folder));
        }
        let script = Script {
            index,
            program,
            links,
            archives: &archives,
        };
        let Some(count) = declared.build_shards else {
            return self.run_part(script, Part::Whole).await;
        };
        let shards = try_join_all((0..count).map(|shard| {
            self.run_part(
                script,
                Part::Shard {
                    index: shard,
                    count,
                },
            )
        }))
        .await?;
        let made: Vec<Arc<Folder>> = shards.into_iter().map(|shard| shard.folder).collect();
        let made = Folder::merge(&made).map_err(failed)?;
        self.run_part(script, Part::Rest(Arc::new(made))).await
    }

    async fn run_part(&self, script: Script<'_>, part: Part) -> Result<ScriptRun, Halt> {
        let cfg = match self.plan.is_for_windows(script.index) {
            true => &self.windows,
            false => &self.linux,
        };
        let action =
            script::run(&self.plan, &self.toolchain, cfg, script, &part).map_err(failed)?;
        self.read_script(script.index, &action).await
    }

    async fn unpack(&self, name: &str, archive: &Archive) -> Result<Arc<Folder>> {
        let running = self.progress.start(&format!("download {name}"));
        let file = self
            .executor
            .download(&archive.url, &archive.sha256)
            .await?;
        drop(running);
        let action = script::unpack(&self.toolchain, name, file)?;
        let finished = self.perform(&action).await?;
        if finished.exit_code != 0 {
            anyhow::bail!("failed to {}:\n{}", action.label, finished.stderr);
        }
        finished
            .folders
            .into_values()
            .next()
            .with_context(|| format!("unpacking {name} left nothing"))
    }

    async fn read_script(&self, index: usize, action: &Action) -> Result<ScriptRun, Halt> {
        let finished = self.perform(action).await.map_err(failed)?;
        let path = rustc::script_folder(&self.plan, index);
        let printed = match finished.files.get(&script::directives_file(&path)) {
            Some(file) => {
                let bytes = self.executor.read(&file.digest).await.map_err(failed)?;
                Some(String::from_utf8_lossy(&bytes).into_owned())
            }
            None => None,
        };
        if finished.exit_code != 0 {
            return Err(failed(anyhow!(
                "failed to {} (exit code {})\n{}{}{}",
                action.label,
                finished.exit_code,
                printed.unwrap_or_default(),
                finished.stdout,
                finished.stderr
            )));
        }
        let printed = printed
            .with_context(|| format!("{} left no directives", action.label))
            .map_err(failed)?;
        let directives = Directives::parse(&printed)
            .with_context(|| format!("failed to {}", action.label))
            .map_err(failed)?;
        if self.plan.placed(index).member {
            for warning in &directives.warnings {
                progress::print(&format!("warning: {warning}\n"));
            }
        }
        let folder = finished
            .folders
            .into_values()
            .next()
            .with_context(|| format!("{} left no output folder", action.label))
            .map_err(failed)?;
        Ok(ScriptRun {
            directives: Arc::new(directives),
            path,
            folder,
        })
    }

    async fn engine(&self) -> Result<Arc<Folder>> {
        let _running = self.progress.start("unpack Chromium");
        launcher(&self.plan.root, &self.toolchain, &self.executor).await
    }

    async fn run_tests(
        &self,
        suite: &Suite,
        program: &Artifact,
        programs: &[(String, Artifact)],
        engine: Option<&Arc<Folder>>,
        show_output: bool,
    ) -> Result<Tested> {
        let prepare = |passed: &[String]| {
            tests::run(
                &self.plan,
                &self.toolchain,
                suite,
                program,
                programs,
                engine,
                passed,
            )
        };
        let whole = prepare(&[])?;
        let key = whole.seal(&Default::default()).digest;
        let store = self.executor.store();
        let known = store.passed(&key);
        let action = match known.is_empty() {
            true => whole,
            false => prepare(&known)?,
        };
        let finished = self.perform(&action).await?;
        let mut outcomes = Outcome::parse(&finished.stdout)?;
        if outcomes.is_empty() && finished.exit_code != 0 {
            anyhow::bail!(
                "{} did not run (exit code {})\n{}",
                action.label,
                finished.exit_code,
                finished.stderr
            );
        }
        if finished.exit_code != 0 {
            let passed: Vec<String> = known
                .iter()
                .cloned()
                .chain(
                    outcomes
                        .iter()
                        .filter(|outcome| outcome.passed())
                        .map(|outcome| outcome.name.clone()),
                )
                .collect();
            store.remember_passed(&key, &passed)?;
        }
        let logs = finished.folders.values().next();
        outcomes.sort_by_key(|outcome| outcome.log);
        for outcome in &outcomes {
            let wants_log = show_output || !outcome.passed();
            let log = match logs.filter(|_| wants_log) {
                Some(logs) => self.log(logs, outcome.log).await?,
                None => None,
            };
            if let Some(log) = &log {
                let verdict = match (outcome.passed(), outcome.timed_out()) {
                    (true, _) => "passed",
                    (false, true) => "timed out",
                    (false, false) => "failed",
                };
                progress::print(&format!(
                    "\n--- {} {} {verdict} after {:.2} s\n{}\n",
                    action.label,
                    outcome.name,
                    outcome.took.as_secs_f64(),
                    log.trim_end()
                ));
            }
        }
        Ok(Tested {
            label: action.label.clone(),
            outcomes,
        })
    }

    async fn log(&self, logs: &Folder, number: usize) -> Result<Option<String>> {
        let Some(file) = logs.file(&number.to_string())? else {
            return Ok(None);
        };
        let bytes = self.executor.read(&file.digest).await?;
        Ok(Some(String::from_utf8_lossy(&bytes).into_owned()))
    }

    async fn perform(&self, action: &Action) -> Result<Finished> {
        let started = self.begun.elapsed();
        let running = self.progress.start(&action.label);
        let finished = self.executor.run(action).await;
        drop(running);
        let finished = finished?;
        self.record(action, &finished, started);
        Ok(finished)
    }

    fn record(&self, action: &Action, finished: &Finished, started: Duration) {
        self.steps().push(Step {
            label: action.label.clone(),
            origin: finished.origin,
            started,
            ended: self.begun.elapsed(),
        });
    }

    fn steps(&self) -> std::sync::MutexGuard<'_, Vec<Step>> {
        self.steps
            .lock()
            .expect("no holder of the steps' lock panics")
    }
}

pub(crate) async fn launcher(
    root: &Path,
    toolchain: &Toolchain,
    executor: &Executor,
) -> Result<Arc<Folder>> {
    let pin = chromium::pin(root)?;
    let archive = executor.download(&pin.url, &pin.sha256).await?;
    let action = chromium::launcher(toolchain, archive)?;
    let finished = executor.run(&action).await?;
    if finished.exit_code != 0 {
        anyhow::bail!("failed to {}:\n{}", action.label, finished.stderr);
    }
    finished
        .folders
        .get(chromium::LAUNCHER)
        .cloned()
        .context("unpacking Chromium left no launcher")
}

fn spawn<T: Clone + Send + Sync + 'static>(
    work: impl Future<Output = Result<T, Halt>> + Send + 'static,
) -> Pending<T> {
    let task = tokio::spawn(work);
    async move {
        task.await
            .unwrap_or_else(|error| Err(Halt::Failed(Arc::new(anyhow!(error)))))
    }
    .boxed()
    .shared()
}

async fn gather<T: Clone>(pending: Vec<(usize, Pending<T>)>) -> Result<Vec<(usize, T)>, Halt> {
    try_join_all(
        pending
            .into_iter()
            .map(|(index, pending)| async move { Ok((index, pending.await.map_err(blocked)?)) }),
    )
    .await
}

async fn gather_one<T: Clone>(pending: Option<Pending<T>>) -> Result<Option<T>, Halt> {
    match pending {
        Some(pending) => pending.await.map(Some).map_err(blocked),
        None => Ok(None),
    }
}

fn blocked(halt: Halt) -> Halt {
    match &halt {
        Halt::Failed(error) if LostBlobs::of(error).is_some() => halt,
        _ => Halt::Blocked,
    }
}

fn failed(error: anyhow::Error) -> Halt {
    if LostBlobs::of(&error).is_none() {
        progress::print(&format!("error: {error:#}\n"));
    }
    Halt::Failed(Arc::new(error))
}
