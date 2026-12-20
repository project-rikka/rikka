use std::collections::BTreeSet;
use std::pin::pin;
use std::time::Duration;

use futures_util::future::{BoxFuture, Either, FutureExt, select};
use futures_util::stream::FuturesUnordered;
use futures_util::{StreamExt, stream};
use music_core::{Error, Result};
use rikka_net::{Bytes, Client, Response, header};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

use crate::plan::{Layout, Piece, Plan};
use crate::spool::Spool;
use crate::web::answer_length;

const CONNECTING: Duration = Duration::from_secs(10);
const STALLED: Duration = Duration::from_secs(30);
const PARTIAL: u16 = 206;
const PAST_THE_END: u16 = 416;

#[derive(Clone, Debug)]
pub struct Fetcher {
    client: Client,
    ahead: usize,
    tries: u32,
}

enum Arrival {
    Bytes(Bytes),
    Ended,
    Failed(Error),
}

enum Cut {
    Network(Error),
    Fatal(Error),
}

enum Sink {
    InOrder(UnboundedSender<Arrival>),
    Placed(usize, UnboundedSender<(usize, Bytes)>),
}

impl Sink {
    fn deliver(&self, bytes: Bytes) {
        let delivered = match self {
            Sink::InOrder(arrivals) => arrivals.send(Arrival::Bytes(bytes)).is_ok(),
            Sink::Placed(index, arrivals) => arrivals.send((*index, bytes)).is_ok(),
        };
        if !delivered {
            tracing::debug!("a piece arrived after its download stopped");
        }
    }
}

struct Reading {
    got: u64,
    length: Option<u64>,
}

struct Order {
    pending: BTreeSet<usize>,
    count: usize,
    tail: Option<usize>,
}

impl Order {
    fn new(count: usize, tail_first: bool) -> Order {
        Order {
            pending: (0..count).collect(),
            count,
            tail: (tail_first && count > 1).then(|| count - 1),
        }
    }

    fn take(&mut self, index: usize) -> bool {
        self.pending.remove(&index)
    }

    fn next(&mut self, reading: usize) -> Option<usize> {
        if self.pending.len() < self.count
            && let Some(tail) = self.tail.take()
            && self.pending.remove(&tail)
        {
            return Some(tail);
        }
        let next = self
            .pending
            .range(reading..)
            .next()
            .or_else(|| self.pending.first())
            .copied()?;
        self.pending.remove(&next);
        Some(next)
    }
}

impl Fetcher {
    pub fn new(agent: &str) -> Fetcher {
        Fetcher {
            client: Client::builder()
                .user_agent(agent)
                .connect_timeout(CONNECTING)
                .read_timeout(STALLED)
                .build()
                .unwrap_or_default(),
            ahead: 1,
            tries: 1,
        }
    }

    #[must_use]
    pub fn ahead(mut self, pieces: usize) -> Fetcher {
        self.ahead = pieces.max(1);
        self
    }

    #[must_use]
    pub fn tries(mut self, tries: u32) -> Fetcher {
        self.tries = tries.max(1);
        self
    }

    pub fn client(&self) -> &Client {
        &self.client
    }

    pub async fn length(&self, url: &str) -> Result<u64> {
        let mut tries = 1;
        loop {
            match answer_length(self.client.head(url)).await {
                Err(Error::Unreachable(reason)) if tries < self.tries => {
                    tracing::debug!("measuring {url} again: {reason}");
                    tries += 1;
                }
                measured => return measured,
            }
        }
    }

    pub async fn fetch(&self, plan: Plan, spool: &mut Spool) -> Result<()> {
        match plan.layout() {
            Some(layout) => self.fetch_anywhere(&plan, &layout, spool).await,
            None => self.fetch_in_order(&plan, spool).await,
        }
    }

    async fn fetch_anywhere(&self, plan: &Plan, layout: &Layout, spool: &mut Spool) -> Result<()> {
        spool.begin_anywhere(layout.total)?;
        spool.write_at(0, &plan.lead)?;
        let demand = spool.demand();
        let mut order = Order::new(plan.pieces.len(), plan.probes_tail);
        let mut written = vec![0_u64; plan.pieces.len()];
        let (arrivals, mut arriving) = unbounded_channel::<(usize, Bytes)>();
        let mut running = FuturesUnordered::new();
        loop {
            if let Some(at) = demand.take_starved() {
                let index = layout.piece_at(at);
                if order.take(index) {
                    running.push(self.placed(plan, index, &arrivals));
                }
            }
            let reading = layout.piece_at(demand.reading());
            while running.len() < self.ahead {
                let Some(index) = order.next(reading) else {
                    break;
                };
                running.push(self.placed(plan, index, &arrivals));
            }
            if running.is_empty() {
                break;
            }
            tokio::select! {
                biased;
                Some((index, bytes)) = arriving.recv() => {
                    spool.write_at(layout.starts[index] + written[index], &bytes)?;
                    written[index] += bytes.len() as u64;
                }
                Some(done) = running.next() => {
                    done?;
                }
                () = demand.starved() => {}
            }
        }
        while let Ok((index, bytes)) = arriving.try_recv() {
            spool.write_at(layout.starts[index] + written[index], &bytes)?;
            written[index] += bytes.len() as u64;
        }
        Ok(())
    }

    fn placed<'a>(
        &'a self,
        plan: &'a Plan,
        index: usize,
        arrivals: &UnboundedSender<(usize, Bytes)>,
    ) -> BoxFuture<'a, Result<bool>> {
        let sink = Sink::Placed(index, arrivals.clone());
        self.piece(plan, &plan.pieces[index], sink).boxed()
    }

    async fn fetch_in_order(&self, plan: &Plan, spool: &mut Spool) -> Result<()> {
        spool.begin(None);
        spool.write(&plan.lead)?;
        let (queue, mut queued) = unbounded_channel();
        let producing = async move {
            stream::iter(plan.pieces.iter().cloned())
                .map(|piece| {
                    let (arrivals, arriving) = unbounded_channel();
                    let _ = queue.send(arriving);
                    async move { self.ordered_piece(plan, &piece, arrivals).await }
                })
                .buffered(self.ahead)
                .for_each(|()| async {})
                .await;
            drop(queue);
        };
        let consuming = async {
            while let Some(mut arriving) = queued.recv().await {
                while let Some(arrival) = arriving.recv().await {
                    match arrival {
                        Arrival::Bytes(bytes) => spool.write(&bytes)?,
                        Arrival::Ended => return Ok(()),
                        Arrival::Failed(error) => return Err(error),
                    }
                }
            }
            Ok(())
        };
        match select(pin!(producing), pin!(consuming)).await {
            Either::Left(((), consuming)) => consuming.await,
            Either::Right((consumed, _)) => consumed,
        }
    }

    async fn ordered_piece(&self, plan: &Plan, piece: &Piece, arrivals: UnboundedSender<Arrival>) {
        let delivered = self
            .piece(plan, piece, Sink::InOrder(arrivals.clone()))
            .await;
        match delivered {
            Ok(true) => {
                let _ = arrivals.send(Arrival::Ended);
            }
            Ok(false) => {}
            Err(error) => {
                let _ = arrivals.send(Arrival::Failed(error));
            }
        }
    }

    async fn piece(&self, plan: &Plan, piece: &Piece, sink: Sink) -> Result<bool> {
        let mut reading = Reading {
            got: 0,
            length: piece.length,
        };
        let mut tries = 1;
        loop {
            match self.attempt(plan, piece, &mut reading, &sink).await {
                Ok(ended) => return Ok(ended),
                Err(Cut::Network(error)) if tries < self.tries => {
                    tracing::debug!("resuming {} from byte {}: {error}", piece.url, reading.got);
                    tries += 1;
                }
                Err(Cut::Network(error) | Cut::Fatal(error)) => return Err(error),
            }
        }
    }

    async fn attempt(
        &self,
        plan: &Plan,
        piece: &Piece,
        reading: &mut Reading,
        sink: &Sink,
    ) -> std::result::Result<bool, Cut> {
        let start = piece.from + reading.got;
        let ranged = piece.ranged || reading.got > 0;
        let mut request = self.client.get(piece.url.as_str());
        for (name, value) in &plan.headers {
            request = request.header(*name, value.as_str());
        }
        if ranged {
            let end = reading
                .length
                .map(|length| (piece.from + length - 1).to_string())
                .unwrap_or_default();
            request = request.header(header::RANGE, format!("bytes={start}-{end}"));
        }
        let mut response = request
            .send()
            .await
            .map_err(|error| Cut::Network(Error::unreachable(error)))?;
        let status = response.status().as_u16();
        if status == PAST_THE_END && plan.open {
            return Ok(true);
        }
        if !response.status().is_success() {
            let refusal =
                Error::from_status(status, format!("{} answered {status}", host(&response)));
            return Err(match refusal {
                Error::Unreachable(_) => Cut::Network(refusal),
                _ => Cut::Fatal(refusal),
            });
        }
        let whole = ranged && status != PARTIAL;
        let length = match reading.length {
            Some(length) => length,
            None => response.content_length().ok_or_else(|| {
                Cut::Fatal(Error::Unreadable(format!(
                    "{} sent a piece without its length",
                    host(&response)
                )))
            })?,
        };
        reading.length = Some(length);
        let mut skip = if whole { start } else { 0 };
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|error| Cut::Network(Error::unreachable(error)))?
        {
            let dropped = skip.min(chunk.len() as u64);
            skip -= dropped;
            let mut fresh = chunk.slice(dropped as usize..);
            let room = length - reading.got;
            if fresh.len() as u64 > room {
                if !whole {
                    return Err(Cut::Fatal(Error::Unreadable(format!(
                        "{} sent more than the {length} bytes requested",
                        host(&response)
                    ))));
                }
                fresh.truncate(room as usize);
            }
            reading.got += fresh.len() as u64;
            if !fresh.is_empty() {
                sink.deliver(fresh);
            }
            if reading.got == length {
                return Ok(false);
            }
        }
        match reading.got == length || plan.open {
            true => Ok(reading.got < length),
            false => Err(Cut::Network(Error::Unreachable(format!(
                "{} ended after {} of {length} bytes",
                host(&response),
                reading.got
            )))),
        }
    }
}

fn host(response: &Response) -> &str {
    response.url().host_str().unwrap_or("the stream host")
}
