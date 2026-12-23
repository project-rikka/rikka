use std::fmt;
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow};
use futures_util::FutureExt;
use futures_util::future::{BoxFuture, Shared, try_join_all};

use crate::action::{Action, Finished, Origin, ROOT};
use crate::cargo::Mode;
use crate::plan::Plan;
use crate::remote::Remote;
use crate::rustc::{self, Artifact, Emit, Inputs, Part, ScriptRun};
use crate::script::Directives;
use crate::toolchain::Toolchain;
use crate::tree::Folder;

const REPLACED_SCRIPTS: [&str; 2] = ["libspa-sys", "pipewire-sys"];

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

#[derive(Debug)]
struct Shop {
    plan: Plan,
    toolchain: Toolchain,
    lints: Vec<String>,
    cfg: Vec<(String, Option<String>)>,
    remote: Remote,
    begun: Instant,
    steps: Mutex<Vec<Step>>,
}

#[derive(Default)]
struct Nodes {
    interface: Option<Pending<Artifact>>,
    object: Option<Pending<Artifact>>,
    script: Option<Pending<ScriptRun>>,
}

pub(crate) struct Built {
    pub(crate) artifacts: Vec<(usize, Result<Artifact, Halt>)>,
    pub(crate) steps: Vec<Step>,
}

pub(crate) struct Engine {
    shop: Arc<Shop>,
}

impl Engine {
    pub(crate) fn new(
        plan: Plan,
        toolchain: Toolchain,
        lints: Vec<String>,
        remote: Remote,
    ) -> Result<Self> {
        let cfg = toolchain.target_cfg()?;
        Ok(Self {
            shop: Arc::new(Shop {
                plan,
                toolchain,
                lints,
                cfg,
                remote,
                begun: Instant::now(),
                steps: Mutex::new(Vec::new()),
            }),
        })
    }

    pub(crate) fn plan(&self) -> &Plan {
        &self.shop.plan
    }

    pub(crate) fn remote(&self) -> &Remote {
        &self.shop.remote
    }

    pub(crate) async fn build(&self, tests: Option<&[String]>) -> Result<Built> {
        let shop = &self.shop;
        shop.remote.provide(&shop.plan.sources()).await?;
        let mut nodes: Vec<Nodes> = Vec::new();
        nodes.resize_with(shop.plan.units.len(), Nodes::default);
        for &index in &shop.plan.order {
            nodes[index] = self.start(index, &nodes);
        }
        let mut artifacts = Vec::new();
        for &root in &shop.plan.roots {
            if let (Mode::Test, Some(arguments)) = (shop.plan.units[root].mode, tests) {
                artifacts.push((root, self.start_tests(root, &nodes, arguments)));
                continue;
            }
            let pending = nodes[root]
                .object
                .clone()
                .or_else(|| nodes[root].interface.clone())
                .context("cargo asked for a target that produces nothing")?;
            artifacts.push((root, pending));
        }
        let mut finished = Vec::new();
        for (root, pending) in artifacts {
            finished.push((root, pending.await));
        }
        let steps = std::mem::take(&mut *shop.steps());
        Ok(Built {
            artifacts: finished,
            steps,
        })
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
        let closure = &shop.plan.closures[index];
        let interfaces: Vec<(usize, Pending<Artifact>)> = closure
            .iter()
            .filter_map(|&unit| Some((unit, nodes[unit].interface.clone()?)))
            .collect();
        let script = shop
            .plan
            .script_run(index)
            .and_then(|run| nodes[run].script.clone());

        if shop.plan.is_linkable(index) && !unit.target.is_proc_macro() {
            let compile = |emit| {
                let (shop, interfaces, script) = (shop.clone(), interfaces.clone(), script.clone());
                pending(async move {
                    let inputs = Inputs {
                        interfaces: gather(interfaces).await?,
                        script: gather_one(script).await?,
                        ..Inputs::default()
                    };
                    shop.compile(index, emit, &inputs).await
                })
            };
            return Nodes {
                interface: Some(compile(Emit::Interface)),
                object: Some(compile(Emit::Object)),
                script: None,
            };
        }

        let objects: Vec<(usize, Pending<Artifact>)> = closure
            .iter()
            .filter(|&&unit| !shop.plan.units[unit].target.is_proc_macro())
            .filter_map(|&unit| Some((unit, nodes[unit].object.clone()?)))
            .collect();
        let scripts: Vec<Pending<ScriptRun>> = closure
            .iter()
            .filter_map(|&unit| nodes[shop.plan.script_run(unit)?].script.clone())
            .collect();
        let linked = {
            let shop = shop.clone();
            pending(async move {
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

    fn start_tests(
        &self,
        index: usize,
        nodes: &[Nodes],
        arguments: &[String],
    ) -> Pending<Artifact> {
        let shop = self.shop.clone();
        let arguments = arguments.to_vec();
        let program = nodes[index].object.clone();
        let programs: Vec<(String, Pending<Artifact>)> = shop.plan.units[index]
            .dependencies
            .iter()
            .filter(|dependency| shop.plan.units[dependency.index].target.is("bin"))
            .filter_map(|dependency| {
                let name = shop.plan.units[dependency.index].target.name.clone();
                Some((name, nodes[dependency.index].object.clone()?))
            })
            .collect();
        pending(async move {
            let program = gather_one(program)
                .await?
                .context("a test was planned without its program")
                .map_err(failed)?;
            let mut beside = Vec::new();
            for (name, pending) in programs {
                beside.push((name, pending.await.map_err(blocked)?));
            }
            let action = rustc::run_tests(
                &shop.plan,
                &shop.toolchain,
                index,
                &program,
                &beside,
                &arguments,
            )
            .map_err(failed)?;
            let finished = shop.perform(&action).await.map_err(failed)?;
            if finished.exit_code != 0 {
                eprint!("{}{}", finished.stdout, finished.stderr);
                return Err(failed(anyhow!("{} failed", action.label)));
            }
            Ok(program)
        })
    }

    fn start_script(&self, index: usize, nodes: &[Nodes]) -> Pending<ScriptRun> {
        let shop = self.shop.clone();
        let unit = &shop.plan.units[index];
        if REPLACED_SCRIPTS.contains(&shop.plan.placed(index).package.name.as_str()) {
            return pending(async move { shop.copy_bindings(index).await });
        }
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
                let links = shop.plan.placed(dependency.index).package.links.clone()?;
                Some((links, run))
            })
            .collect();
        pending(async move {
            let program = program.ok_or_else(|| {
                Halt::Failed(Arc::new(anyhow!(
                    "cargo planned a script run without a script"
                )))
            })?;
            let program = program.await.map_err(blocked)?;
            let mut linked = Vec::new();
            for (name, run) in links {
                let run = run.await.map_err(blocked)?;
                linked.push((name, run.directives.clone(), run));
            }
            shop.run_script(index, &program, &linked).await
        })
    }
}

impl Shop {
    async fn compile(&self, index: usize, emit: Emit, inputs: &Inputs) -> Result<Artifact, Halt> {
        let action = rustc::compile(
            &self.plan,
            &self.toolchain,
            &self.lints,
            index,
            emit,
            inputs,
        )
        .map_err(failed)?;
        let finished = self.perform(&action).await.map_err(failed)?;
        if emit != Emit::Object {
            show_diagnostics(&finished.stderr);
        }
        if finished.exit_code != 0 {
            if emit == Emit::Object {
                show_diagnostics(&finished.stderr);
            }
            return Err(failed(anyhow!(
                "{} failed with exit code {}",
                action.label,
                finished.exit_code
            )));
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
        links: &[(String, Arc<Directives>, ScriptRun)],
    ) -> Result<ScriptRun, Halt> {
        let run = async |part: Part| {
            let action = rustc::run_script(
                &self.plan,
                &self.toolchain,
                &self.cfg,
                index,
                program,
                links,
                &part,
            )
            .map_err(failed)?;
            self.read_script(index, &action).await
        };
        let Some(count) = self.plan.placed(index).build_shards else {
            return run(Part::Whole).await;
        };
        let shards =
            try_join_all((0..count).map(|index| run(Part::Shard { index, count }))).await?;
        let made: Vec<Arc<Folder>> = shards.into_iter().map(|shard| shard.folder).collect();
        let made = Folder::merge(&made).map_err(failed)?;
        run(Part::Rest(Arc::new(made))).await
    }

    async fn copy_bindings(&self, index: usize) -> Result<ScriptRun, Halt> {
        let folder = rustc::script_folder(&self.plan, index);
        let mut environment = self.toolchain.environment();
        environment.extend(self.toolchain.generators());
        let name = &self.plan.placed(index).package.name;
        let action = Action {
            label: format!("copy the bindings of {name}"),
            arguments: vec![
                self.toolchain.bash.clone(),
                "-euc".to_owned(),
                format!(
                    "mkdir -p {folder}\n\
                     cp --no-preserve=mode \"$RIKKA_RUST_BINDINGS\"/{name}/* {folder}/\n\
                     echo cargo::rustc-link-search=native={ROOT}/{folder}\n\
                     while read -r library; do echo \"cargo::rustc-link-lib=$library\"; done <{folder}/links"
                ),
            ],
            environment,
            inputs: Default::default(),
            lent: Vec::new(),
            outputs: vec![folder],
        };
        self.read_script(index, &action).await
    }

    async fn read_script(&self, index: usize, action: &Action) -> Result<ScriptRun, Halt> {
        let finished = self.perform(action).await.map_err(failed)?;
        if finished.exit_code != 0 {
            return Err(failed(anyhow!(
                "{} failed with exit code {}\n{}{}",
                action.label,
                finished.exit_code,
                finished.stdout,
                finished.stderr
            )));
        }
        let directives = Directives::parse(&finished.stdout)
            .with_context(|| format!("{} failed", action.label))
            .map_err(failed)?;
        if self.plan.placed(index).member {
            for warning in &directives.warnings {
                eprintln!("warning: {warning}");
            }
        }
        let folder: Arc<Folder> = finished
            .folders
            .into_values()
            .next()
            .with_context(|| format!("{} left no output folder", action.label))
            .map_err(failed)?;
        Ok(ScriptRun {
            directives: Arc::new(directives),
            path: rustc::script_folder(&self.plan, index),
            folder,
        })
    }

    async fn perform(&self, action: &Action) -> Result<Finished> {
        let started = self.begun.elapsed();
        let finished = self.remote.run(action).await?;
        self.steps().push(Step {
            label: action.label.clone(),
            origin: finished.origin,
            started,
            ended: self.begun.elapsed(),
        });
        Ok(finished)
    }

    fn steps(&self) -> std::sync::MutexGuard<'_, Vec<Step>> {
        self.steps
            .lock()
            .expect("no holder of the steps' lock panics")
    }
}

fn pending<T: Clone + Send + Sync + 'static>(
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

fn blocked(_: Halt) -> Halt {
    Halt::Blocked
}

fn failed(error: anyhow::Error) -> Halt {
    eprintln!("error: {error:#}");
    Halt::Failed(Arc::new(error))
}

fn show_diagnostics(stderr: &str) {
    #[derive(serde::Deserialize)]
    struct Diagnostic {
        rendered: Option<String>,
    }

    for line in stderr.lines() {
        match serde_json::from_str::<Diagnostic>(line) {
            Ok(Diagnostic {
                rendered: Some(rendered),
            }) => eprint!("{rendered}"),
            Ok(_) => {}
            Err(_) => eprintln!("{line}"),
        }
    }
}
