use std::collections::VecDeque;
use std::sync::{Arc, Weak};

use jiff::Timestamp;
use rikka_nt_abi::NtStatus;
use rikka_nt_http::{Answer, Framing, Head, Method, Url};
use rikka_nt_kernel::subsystem::{Operation, User};
use rikka_nt_shared::{Condvar, Mutex};

use crate::code;
use crate::connection::{Connection, Job};
use crate::queue::Queue;
use crate::response::{Piece, len_of};

const MOST_WAITING: usize = 256 << 10;

#[derive(Debug)]
pub(crate) struct Outcome {
    pub(crate) status: NtStatus,
    pub(crate) bytes: Vec<u8>,
    pub(crate) moved: usize,
}

impl Outcome {
    pub(crate) fn only(status: NtStatus) -> Self {
        Self {
            status,
            bytes: Vec::new(),
            moved: 0,
        }
    }

    pub(crate) fn complete(&self, operation: &Operation) {
        operation.complete(self.status, &self.bytes, self.moved);
    }
}

pub(crate) fn settle(operation: &Operation, outcome: Option<Outcome>, moved_to: u64) -> u32 {
    let tell = |moved: usize| {
        if moved_to != 0 && User::new(moved_to).write(moved as u32).is_err() {
            tracing::debug!("program gave no room for a length");
        }
    };
    let (status, moved) = match outcome {
        Some(outcome) => {
            if !outcome.status.is_error() && operation.claim() {
                outcome.complete(operation);
            }
            (outcome.status, outcome.moved)
        }
        None => match operation.wait() {
            Some(answer) => answer,
            None => return code::IO_PENDING,
        },
    };
    tell(moved);
    code::of_status(status)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    Arriving,
    Over,
    Broken,
}

#[derive(Debug)]
struct BodyReader {
    operation: Operation,
    fills: bool,
}

impl BodyReader {
    fn is_ready(&self, state: &State) -> bool {
        let wanted = if self.fills {
            self.operation.capacity()
        } else {
            1
        };
        state.phase != Phase::Arriving || state.body.len() >= wanted
    }
}

#[derive(Debug)]
struct State {
    body: Vec<u8>,
    phase: Phase,
    readers: VecDeque<BodyReader>,
    awaits_go_ahead: bool,
    is_answered: bool,
    is_tunnel: bool,
    disconnects: bool,
    is_finished: bool,
}

impl State {
    fn read(&mut self, capacity: usize) -> Outcome {
        let len = self.body.len().min(capacity);
        if len == 0 && self.phase != Phase::Arriving {
            return Outcome::only(match self.phase {
                Phase::Broken => NtStatus::CONNECTION_INVALID,
                Phase::Arriving | Phase::Over => NtStatus::END_OF_FILE,
            });
        }
        Outcome {
            status: NtStatus::SUCCESS,
            bytes: self.body.drain(..len).collect(),
            moved: len,
        }
    }

    fn serve(&mut self) {
        while let Some(reader) = self.readers.pop_front() {
            if !reader.is_ready(self) {
                self.readers.push_front(reader);
                return;
            }
            if reader.operation.claim() {
                let outcome = self.read(reader.operation.capacity());
                outcome.complete(&reader.operation);
            }
        }
    }
}

#[derive(Debug)]
pub(crate) struct Arrival {
    pub(crate) context: u64,
    pub(crate) head: Head,
    pub(crate) head_len: usize,
    pub(crate) url: Url,
    pub(crate) framing: Framing,
}

#[derive(Debug)]
pub(crate) struct Exchange {
    pub(crate) number: u64,
    pub(crate) arrival: Arrival,
    pub(crate) connection: Arc<Connection>,
    queue: Weak<Queue>,
    state: Mutex<State>,
    has_room: Condvar,
}

impl Exchange {
    pub(crate) fn new(
        number: u64,
        arrival: Arrival,
        queue: &Arc<Queue>,
        connection: &Arc<Connection>,
    ) -> Self {
        let has_body = arrival.framing != Framing::Empty;
        Self {
            number,
            connection: connection.clone(),
            queue: Arc::downgrade(queue),
            state: Mutex::new(State {
                body: Vec::new(),
                phase: if has_body {
                    Phase::Arriving
                } else {
                    Phase::Over
                },
                readers: VecDeque::new(),
                awaits_go_ahead: has_body && arrival.head.awaits_go_ahead(),
                is_answered: false,
                is_tunnel: false,
                disconnects: false,
                is_finished: false,
            }),
            arrival,
            has_room: Condvar::new(),
        }
    }

    pub(crate) fn has_body(&self) -> bool {
        self.arrival.framing != Framing::Empty
    }

    pub(crate) fn is_finished(&self) -> bool {
        self.state.lock().is_finished
    }

    pub(crate) fn is_tunnel(&self) -> bool {
        self.state.lock().is_tunnel
    }

    pub(crate) fn disconnects(&self) -> bool {
        self.state.lock().disconnects
    }

    pub(crate) fn take_in(&self, bytes: &[u8]) {
        let mut state = self.state.lock();
        state.awaits_go_ahead &= bytes.is_empty();
        if !state.is_finished {
            state.body.extend_from_slice(bytes);
            state.serve();
        }
        let is_full = |state: &mut State| {
            state.body.len() > MOST_WAITING && state.readers.is_empty() && !state.is_finished
        };
        drop(self.has_room.wait_while(state, is_full));
    }

    pub(crate) fn end_body(&self, phase: Phase) {
        let mut state = self.state.lock();
        state.phase = phase;
        state.serve();
    }

    pub(crate) fn read_body(&self, operation: &Operation, fills: bool) -> Option<Outcome> {
        let mut state = self.state.lock();
        if std::mem::take(&mut state.awaits_go_ahead) {
            self.connection.send(Job {
                pieces: vec![Piece::Bytes(b"HTTP/1.1 100 Continue\r\n\r\n".to_vec())],
                ..Job::default()
            });
        }
        let reader = BodyReader {
            operation: operation.clone(),
            fills,
        };
        if state.readers.is_empty() && reader.is_ready(&state) {
            let outcome = state.read(operation.capacity());
            self.has_room.notify_all();
            return Some(outcome);
        }
        operation.defer();
        state.readers.push_back(reader);
        self.has_room.notify_all();
        None
    }

    pub(crate) fn answer(
        self: &Arc<Self>,
        mut answer: Answer,
        mut pieces: Vec<Piece>,
        sending: Sending,
        operation: &Operation,
    ) -> Option<Outcome> {
        let head = &self.arrival.head;
        let mut state = self.state.lock();
        if state.is_answered || state.is_finished {
            return Some(Outcome::only(NtStatus::CONNECTION_INVALID));
        }
        answer.len = sending.is_last.then(|| len_of(&pieces));
        answer.disconnects = sending.disconnects || state.awaits_go_ahead;
        let written = answer.write(Some(head), Timestamp::now());
        let is_interim = (100..200).contains(&answer.status) && answer.status != 101;
        state.is_answered = !is_interim;
        state.disconnects = written.disconnects;
        if sending.is_opaque || answer.status == 101 {
            state.is_tunnel = true;
            state.disconnects = true;
            state.phase = Phase::Arriving;
            self.connection.look_again();
        }
        drop(state);
        if head.method() == Method::HEAD {
            pieces.clear();
        }
        pieces.insert(0, Piece::Bytes(written.bytes));
        self.send(pieces, sending.is_last && !is_interim, operation);
        None
    }

    pub(crate) fn go_on(
        self: &Arc<Self>,
        pieces: Vec<Piece>,
        sending: Sending,
        operation: &Operation,
    ) -> Option<Outcome> {
        let mut state = self.state.lock();
        if !state.is_answered || state.is_finished {
            return Some(Outcome::only(NtStatus::CONNECTION_INVALID));
        }
        state.disconnects |= sending.disconnects;
        drop(state);
        self.send(pieces, sending.is_last, operation);
        None
    }

    fn send(self: &Arc<Self>, pieces: Vec<Piece>, is_last: bool, operation: &Operation) {
        operation.defer();
        self.connection.send(Job {
            pieces,
            operation: Some(operation.clone()),
            ends: is_last.then(|| self.clone()),
            disconnects: false,
        });
    }

    pub(crate) fn finish(&self) {
        let mut state = self.state.lock();
        state.is_finished = true;
        state.body = Vec::new();
        if state.phase == Phase::Arriving {
            state.phase = Phase::Broken;
        }
        state.serve();
        drop(state);
        self.has_room.notify_all();
        if let Some(queue) = self.queue.upgrade() {
            queue.forget(self.number);
        }
        self.connection.look_again();
    }

    pub(crate) fn abort(&self) {
        self.state.lock().disconnects = true;
        self.connection.cut();
        self.finish();
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Sending {
    pub(crate) is_last: bool,
    pub(crate) disconnects: bool,
    pub(crate) is_opaque: bool,
}

impl Sending {
    pub(crate) fn of(flags: u32) -> Self {
        const DISCONNECTS: u32 = 0x1;
        const HAS_MORE: u32 = 0x2;
        const IS_OPAQUE: u32 = 0x40;
        let has = |flag: u32| flags & flag != 0;
        Self {
            is_last: !has(HAS_MORE),
            disconnects: has(DISCONNECTS),
            is_opaque: has(IS_OPAQUE),
        }
    }
}
