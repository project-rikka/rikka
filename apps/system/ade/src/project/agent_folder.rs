use std::path::Path;

use ade_git::{Error, Repo};
use ade_scope::Scope;
use rikka_sync::Mutex;

const SUMMARY: &str = "update agent notes";

static SYNCING: Mutex<()> = Mutex::new(());

pub(crate) fn sync(project: &Path) {
    let Some(folder) = Scope::Project.rikka(Some(project)) else {
        return;
    };
    let Some(repo) = own_repository(&folder) else {
        return;
    };
    let _syncing = SYNCING.lock();
    if let Err(error) = record(&repo) {
        tracing::warn!(%error, path = %folder.display(), "failed to sync the agent folder");
    }
}

fn own_repository(folder: &Path) -> Option<Repo> {
    let folder = folder.canonicalize().ok()?;
    let repo = Repo::discover(&folder).ok()?;
    (repo.root() == folder).then_some(repo)
}

fn record(repo: &Repo) -> ade_git::Result<()> {
    repo.commit_all(SUMMARY)?;
    let status = repo.status()?;
    if status.upstream().is_some() && !status.is_upstream_gone() && status.ahead() == 0 {
        return Ok(());
    }
    match repo.push(&status, |_| {}) {
        Err(Error::Remoteless) => Ok(()),
        Err(Error::Rejected) => {
            repo.pull(&status, |_| {})?;
            repo.push(&repo.status()?, |_| {})
        }
        pushed => pushed,
    }
}
