use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use rikka_nt_abi::NtStatus;
use rikka_nt_kernel::subsystem::{Operation, Width};
use rikka_nt_shared::Mutex;

use crate::exchange::{Exchange, Outcome};
use crate::request;

const UNAVAILABLE: u16 = 503;

#[derive(Debug)]
struct State {
    ready: VecDeque<Arc<Exchange>>,
    waiting: VecDeque<Operation>,
    known: HashMap<u64, Arc<Exchange>>,
    most_ready: usize,
    is_shut: bool,
}

#[derive(Debug)]
pub(crate) struct Queue(Mutex<State>);

impl Default for Queue {
    fn default() -> Self {
        const MOST_READY: usize = 1000;
        Self(Mutex::new(State {
            ready: VecDeque::new(),
            waiting: VecDeque::new(),
            known: HashMap::new(),
            most_ready: MOST_READY,
            is_shut: false,
        }))
    }
}

fn told(exchange: &Exchange, operation: &Operation) -> Outcome {
    const IDENTIFIED: usize = 24;
    let mut bytes = request::write(exchange, operation.buffer(), Width::of_process());
    let moved = bytes.len();
    let fits = moved <= operation.capacity();
    if !fits {
        bytes.truncate(IDENTIFIED);
    }
    Outcome {
        status: if fits {
            NtStatus::SUCCESS
        } else {
            NtStatus::BUFFER_OVERFLOW
        },
        bytes,
        moved,
    }
}

impl Queue {
    pub(crate) fn offer(&self, exchange: &Arc<Exchange>) -> Result<(), u16> {
        let mut state = self.0.lock();
        if state.is_shut || state.ready.len() >= state.most_ready {
            return Err(UNAVAILABLE);
        }
        state.known.insert(exchange.number, exchange.clone());
        while let Some(operation) = state.waiting.pop_front() {
            if operation.claim() {
                told(exchange, &operation).complete(&operation);
                return Ok(());
            }
        }
        state.ready.push_back(exchange.clone());
        Ok(())
    }

    pub(crate) fn receive(&self, operation: &Operation, number: u64) -> Option<Outcome> {
        let mut state = self.0.lock();
        if number != 0 {
            return Some(match state.known.get(&number) {
                Some(exchange) => told(exchange, operation),
                None => Outcome::only(NtStatus::CONNECTION_INVALID),
            });
        }
        if let Some(exchange) = state.ready.pop_front() {
            return Some(told(&exchange, operation));
        }
        if state.is_shut {
            return Some(Outcome::only(NtStatus::END_OF_FILE));
        }
        operation.defer();
        state.waiting.push_back(operation.clone());
        None
    }

    pub(crate) fn find(&self, number: u64) -> Option<Arc<Exchange>> {
        self.0.lock().known.get(&number).cloned()
    }

    pub(crate) fn forget(&self, number: u64) {
        let mut state = self.0.lock();
        state.ready.retain(|exchange| exchange.number != number);
        state.known.remove(&number);
    }

    pub(crate) fn limit(&self) -> u32 {
        self.0.lock().most_ready as u32
    }

    pub(crate) fn set_limit(&self, limit: u32) {
        self.0.lock().most_ready = limit as usize;
    }

    pub(crate) fn shut(&self) {
        let waiting = {
            let mut state = self.0.lock();
            state.is_shut = true;
            std::mem::take(&mut state.waiting)
        };
        for operation in waiting {
            if operation.claim() {
                Outcome::only(NtStatus::CANCELLED).complete(&operation);
            }
        }
    }

    pub(crate) fn close(&self) {
        self.shut();
        let known = std::mem::take(&mut self.0.lock().known);
        for exchange in known.into_values() {
            exchange.abort();
        }
    }
}
