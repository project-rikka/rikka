use std::convert::Infallible;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};

use futures_util::Stream;
use rikka_icons::Icons;
use rikka_worker::{Observable, Stop, Worker};

const NAME: &str = "rikka-icon-index";

#[derive(Clone, Debug, PartialEq, Eq)]
struct Wanted {
    theme: String,
    scan: u64,
}

enum Job {
    Index {
        wanted: Wanted,
        base: Option<Arc<Icons>>,
    },
    Stop,
}

struct Jobs(Sender<Job>);

impl Stop for Jobs {
    fn stop(&self) {
        let _ = self.0.send(Job::Stop);
    }
}

pub(crate) struct Indexer {
    worker: Option<Worker<Jobs>>,
    answers: Receiver<Arc<Icons>>,
    answering: Sender<Arc<Icons>>,
    asked: Option<Wanted>,
    indexed: Observable<()>,
}

impl Indexer {
    pub(crate) fn start() -> Indexer {
        let indexed = Observable::default();
        let (answering, answers) = mpsc::channel();
        let (jobs_tx, jobs) = mpsc::channel();
        let worker = Worker::spawn(NAME, Jobs(jobs_tx), {
            let answering = answering.clone();
            let indexed = indexed.clone();
            move || {
                Ok::<_, Infallible>(move || {
                    for job in jobs {
                        let Job::Index { wanted, base } = job else {
                            return;
                        };
                        let icons = index(&wanted.theme, base.as_deref());
                        if answering.send(icons).is_err() {
                            return;
                        }
                        indexed.set(());
                    }
                })
            }
        })
        .inspect_err(|error| {
            tracing::warn!("cannot index icon themes off the UI thread, indexing inline: {error}");
        })
        .ok();
        Indexer {
            worker,
            answers,
            answering,
            asked: None,
            indexed,
        }
    }

    pub(crate) fn changes(&self) -> impl Stream<Item = ()> + Send + 'static + use<> {
        self.indexed.changes()
    }

    pub(crate) fn want(&mut self, theme: &str, scan: u64, base: Option<&Arc<Icons>>) {
        let wanted = Wanted {
            theme: theme.to_owned(),
            scan,
        };
        if self.asked.as_ref() == Some(&wanted) {
            return;
        }
        self.asked = Some(wanted.clone());
        let base = base.cloned();
        let Some(worker) = &self.worker else {
            let icons = index(&wanted.theme, base.as_deref());
            let _ = self.answering.send(icons);
            return;
        };
        if worker.handle().0.send(Job::Index { wanted, base }).is_err() {
            tracing::warn!("the icon indexer stopped");
        }
    }

    pub(crate) fn take(&self) -> Option<Arc<Icons>> {
        self.answers.try_iter().last()
    }
}

fn index(theme: &str, base: Option<&Icons>) -> Arc<Icons> {
    let icons = match base {
        Some(base) if base.theme() == theme => base.refreshed(),
        _ => Icons::new(theme),
    };
    icons.index();
    Arc::new(icons)
}

impl std::fmt::Debug for Indexer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Indexer")
            .field("asked", &self.asked)
            .finish_non_exhaustive()
    }
}
