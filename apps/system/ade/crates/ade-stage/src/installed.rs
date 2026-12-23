use std::path::PathBuf;
use std::sync::{Arc, mpsc};

use futures_util::Stream;
use futures_util::future::join_all;
use futures_util::stream::unfold;
use rikka_assist::{Apps, Manifest};
use rikka_sync::Mutex;
use rikka_xdg::{Catalog, Watch};
use tokio::sync::watch;

use crate::hosted::Follower;

const THREAD_NAME: &str = "ade-agent-apps";

/// An installed app that describes its tools.
#[derive(Clone, Debug, PartialEq)]
pub struct AgentApp {
    program: PathBuf,
    manifest: Arc<Manifest>,
}

impl AgentApp {
    #[must_use]
    pub fn new(program: impl Into<PathBuf>, manifest: Manifest) -> AgentApp {
        AgentApp {
            program: program.into(),
            manifest: Arc::new(manifest),
        }
    }

    pub(crate) fn program(&self) -> &PathBuf {
        &self.program
    }

    #[must_use]
    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }
}

/// The apps agents can open for themselves, kept up to date with the installed ones.
#[derive(Clone)]
pub struct Installed(Arc<Known>);

struct Known {
    apps: watch::Sender<Arc<[AgentApp]>>,
    followers: Mutex<Vec<Follower>>,
}

impl Installed {
    #[must_use]
    pub fn new(apps: impl IntoIterator<Item = AgentApp>) -> Installed {
        Installed(Arc::new(Known {
            apps: watch::channel(apps.into_iter().collect()).0,
            followers: Mutex::default(),
        }))
    }

    /// Finds the installed apps in the background and teaches `labels` their tools' names.
    #[must_use]
    pub fn discover(labels: Apps) -> Installed {
        let installed = Installed::new([]);
        let known = installed.clone();
        let spawned = std::thread::Builder::new()
            .name(THREAD_NAME.to_owned())
            .spawn(move || known.follow_entries(&labels));
        if let Err(error) = spawned {
            tracing::warn!(%error, "failed to look for apps with tools");
        }
        installed
    }

    #[must_use]
    pub fn apps(&self) -> Arc<[AgentApp]> {
        Arc::clone(&self.0.apps.borrow())
    }

    /// Yields each time the set of apps or their tools changed.
    pub fn changes(&self) -> impl Stream<Item = ()> + Send + 'static {
        unfold(self.0.apps.subscribe(), |mut apps| async move {
            apps.changed().await.ok()?;
            Some(((), apps))
        })
    }

    pub(crate) fn followed_by(&self, follower: Follower) {
        let mut followers = self.0.followers.lock();
        followers.retain(Follower::is_alive);
        follower.restock(&self.apps());
        followers.push(follower);
    }

    fn follow_entries(&self, labels: &Apps) {
        let runtime = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(runtime) => runtime,
            Err(error) => return tracing::warn!(%error, "failed to look for apps with tools"),
        };
        let (changed, changes) = mpsc::channel();
        let _watch = Watch::applications(move || {
            let _ = changed.send(());
        })
        .inspect_err(|error| tracing::warn!(%error, "newly installed apps go unnoticed"));
        loop {
            let apps = runtime.block_on(read());
            for app in &apps {
                labels.learn(app.manifest());
            }
            self.replace(apps);
            if changes.recv().is_err() {
                return;
            }
            changes.try_iter().for_each(drop);
        }
    }

    fn replace(&self, apps: Vec<AgentApp>) {
        let apps: Arc<[AgentApp]> = apps.into();
        if self.apps() == apps {
            return;
        }
        let followers = self.0.followers.lock();
        self.0.apps.send_replace(Arc::clone(&apps));
        for follower in followers.iter() {
            follower.restock(&apps);
        }
    }
}

impl std::fmt::Debug for Installed {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Installed")
            .field("apps", &self.apps().len())
            .finish_non_exhaustive()
    }
}

async fn read() -> Vec<AgentApp> {
    let catalog = Catalog::read();
    let described = catalog
        .entries()
        .iter()
        .filter(|entry| entry.agent_tools && entry.is_installed())
        .filter_map(|entry| {
            let program = entry.command()?.into_iter().next()?;
            Some((&entry.id, rikka_open::companion(&program)))
        })
        .map(async |(id, program)| (id, Manifest::read(&program).await, program));
    let mut apps: Vec<AgentApp> = Vec::new();
    for (id, manifest, program) in join_all(described).await {
        match manifest {
            Ok(manifest) => {
                let taken = apps
                    .iter()
                    .any(|app| app.manifest().kit().eq_ignore_ascii_case(manifest.kit()));
                match taken {
                    true => tracing::warn!("{} is installed twice", manifest.kit()),
                    false => apps.push(AgentApp::new(program, manifest)),
                }
            }
            Err(error) => tracing::warn!("{id} has no usable tools: {error}"),
        }
    }
    apps.sort_by(|one, other| one.manifest().kit().cmp(other.manifest().kit()));
    apps
}
