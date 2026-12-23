use std::future::Future;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;

use crate::asking::{Unanswered, ask};

const PATIENCE: Duration = Duration::from_secs(10);

/// The files an app has open, so that its host can open them elsewhere.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Documents {
    pub files: Vec<PathBuf>,
    /// Whether anything open holds changes no file has yet.
    pub unsaved: bool,
}

impl Documents {
    /// What a window has open, from each document's file and whether it has unsaved changes.
    pub fn of(documents: impl IntoIterator<Item = (Option<PathBuf>, bool)>) -> Documents {
        documents
            .into_iter()
            .fold(Documents::default(), |mut all, (file, unsaved)| {
                all.files.extend(file);
                all.unsaved |= unsaved;
                all
            })
    }

    fn join(&mut self, other: Documents) {
        self.files.extend(other.files);
        self.unsaved |= other.unsaved;
    }
}

type Ask = dyn Fn(oneshot::Sender<Documents>) -> bool + Send + Sync;

#[derive(Clone)]
pub(crate) struct Reading(Arc<Ask>);

impl Reading {
    pub(crate) fn new<S>(
        ask: impl Fn(oneshot::Sender<Documents>) -> Result<(), S> + Send + Sync + 'static,
    ) -> Reading {
        Reading(Arc::new(move |answer| ask(answer).is_ok()))
    }

    fn read(&self) -> impl Future<Output = Result<Documents, Unanswered>> + Send + 'static {
        let sending = Arc::clone(&self.0);
        ask(
            move |answer| sending(answer).then_some(()).ok_or(()),
            Some(PATIENCE),
        )
    }
}

pub(crate) async fn read_all(windows: Vec<Reading>) -> Result<Documents, String> {
    let asked: Vec<_> = windows.iter().map(Reading::read).collect();
    let mut open = Documents::default();
    for answer in asked {
        open.join(answer.await.map_err(|unanswered| unanswered.to_string())?);
    }
    Ok(open)
}

impl std::fmt::Debug for Reading {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Reading").finish_non_exhaustive()
    }
}
