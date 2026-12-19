use std::collections::HashMap;
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use rikka_languages::Language;
use rikka_sync::Mutex;
use rikka_translate::{Adapter, Failure, Job, Output, Translator, Unit};
use tokio::sync::{mpsc, oneshot};

use crate::passage::Passage;
use crate::translated::Translated;
use crate::units::encode;

const GATHER: Duration = Duration::from_millis(30);
const MOST_GATHERED_UNITS: usize = 200;
const RATE_LIMIT_REST: Duration = Duration::from_secs(60);

#[derive(Clone)]
pub struct Client {
    inner: Arc<Inner>,
}

struct Inner {
    translator: Translator,
    requests: OnceLock<mpsc::UnboundedSender<Request>>,
}

struct Request {
    adapter: &'static dyn Adapter,
    to: Language,
    units: Vec<Unit>,
    answer: oneshot::Sender<Result<Vec<Output>, Failure>>,
}

type Resting = Arc<Mutex<HashMap<&'static str, Instant>>>;

impl Client {
    pub fn new() -> rikka_translate::Result<Client> {
        Ok(Client {
            inner: Arc::new(Inner {
                translator: Translator::new()?,
                requests: OnceLock::new(),
            }),
        })
    }

    pub async fn translate<M: Clone>(
        &self,
        adapter: &'static dyn Adapter,
        to: Language,
        passage: Passage<M>,
    ) -> Result<Translated<M>, Failure> {
        if !passage.has_words() {
            return Ok(Translated::new(passage, None));
        }
        let encoded = encode(&passage);
        if encoded.units.is_empty() {
            return Ok(Translated::new(passage, None));
        }
        let (answer, answered) = oneshot::channel();
        let request = Request {
            adapter,
            to,
            units: encoded.units,
            answer,
        };
        self.requests()
            .send(request)
            .map_err(|_| Failure::Service)?;
        let outputs = answered.await.map_err(|_| Failure::Service)??;
        Ok(encoded.plans.decode(outputs))
    }

    fn requests(&self) -> &mpsc::UnboundedSender<Request> {
        self.inner.requests.get_or_init(|| {
            let (sender, receiver) = mpsc::unbounded_channel();
            tokio::spawn(gather(
                self.inner.translator.clone(),
                Arc::new(Mutex::new(HashMap::new())),
                receiver,
            ));
            sender
        })
    }
}

impl fmt::Debug for Client {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Client").finish_non_exhaustive()
    }
}

async fn gather(
    translator: Translator,
    resting: Resting,
    mut requests: mpsc::UnboundedReceiver<Request>,
) {
    while let Some(first) = requests.recv().await {
        let deadline = tokio::time::Instant::now() + GATHER;
        let mut units = first.units.len();
        let mut batch = vec![first];
        while units < MOST_GATHERED_UNITS {
            match tokio::time::timeout_at(deadline, requests.recv()).await {
                Ok(Some(request)) => {
                    units += request.units.len();
                    batch.push(request);
                }
                Ok(None) | Err(_) => break,
            }
        }
        while !batch.is_empty() {
            let service = batch[0].adapter.service().id;
            let to = batch[0].to;
            let (group, rest): (Vec<Request>, Vec<Request>) = batch
                .into_iter()
                .partition(|request| request.adapter.service().id == service && request.to == to);
            batch = rest;
            tokio::spawn(serve(translator.clone(), Arc::clone(&resting), group));
        }
    }
}

fn serve(
    translator: Translator,
    resting: Resting,
    group: Vec<Request>,
) -> Pin<Box<dyn Future<Output = ()> + Send>> {
    Box::pin(async move {
        let adapter = group[0].adapter;
        let service = adapter.service().id;
        let rests = resting
            .lock()
            .get(service)
            .is_some_and(|until| Instant::now() < *until);
        if rests {
            answer_all(group, Failure::Busy);
            return;
        }
        let to = group[0].to;
        let units: Vec<Unit> = group
            .iter()
            .flat_map(|request| request.units.iter().cloned())
            .collect();
        match translator.translate(adapter, Job::new(to, units)).await {
            Ok(translation) => {
                let mut outputs = translation.outputs.into_iter();
                for request in group {
                    let mine: Vec<Output> = outputs.by_ref().take(request.units.len()).collect();
                    let _ = request.answer.send(Ok(mine));
                }
            }
            Err(error) => {
                tracing::debug!(%error, "translation failed");
                match error.failure() {
                    Failure::Busy => {
                        resting
                            .lock()
                            .insert(service, Instant::now() + RATE_LIMIT_REST);
                        answer_all(group, Failure::Busy);
                    }
                    Failure::Service if group.len() > 1 => {
                        for request in group {
                            tokio::spawn(serve(
                                translator.clone(),
                                Arc::clone(&resting),
                                vec![request],
                            ));
                        }
                    }
                    failure => answer_all(group, failure),
                }
            }
        }
    })
}

fn answer_all(group: Vec<Request>, failure: Failure) {
    for request in group {
        let _ = request.answer.send(Err(failure));
    }
}
