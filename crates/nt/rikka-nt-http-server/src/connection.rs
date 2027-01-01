use std::collections::HashMap;
use std::io::{self, Read, Seek as _, SeekFrom, Write as _};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::os::fd::OwnedFd;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Weak};
use std::thread::Builder;
use std::time::{Duration, Instant};

use jiff::Timestamp;
use rikka_nt_abi::NtStatus;
use rikka_nt_http::{Answer, Chunks, Fault, Framing, Head, Url};
use rikka_nt_kernel::subsystem::Operation;
use rikka_nt_shared::{Mutex, Private};
use rustix::event::{EventfdFlags, PollFd, PollFlags, Timespec, eventfd, poll};

use crate::exchange::{Arrival, Exchange, Outcome, Phase};
use crate::response::Piece;
use crate::routes;

const PATIENCE: Duration = Duration::from_mins(2);
const LINGERS: Duration = Duration::from_secs(2);

static KNOWN: Mutex<Option<HashMap<u64, Weak<Connection>>>> = Mutex::new(None);

#[derive(Debug, Default)]
pub(crate) struct Job {
    pub(crate) pieces: Vec<Piece>,
    pub(crate) operation: Option<Operation>,
    pub(crate) ends: Option<Arc<Exchange>>,
    pub(crate) disconnects: bool,
}

#[derive(Debug, Default)]
struct Watch {
    is_gone: bool,
    waiting: Vec<Operation>,
}

#[derive(Debug)]
pub(crate) struct Connection {
    pub(crate) number: u64,
    pub(crate) local: SocketAddr,
    pub(crate) remote: SocketAddr,
    stream: Arc<TcpStream>,
    wake: OwnedFd,
    jobs: Sender<Job>,
    watch: Mutex<Watch>,
}

fn next_number() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    LAST.fetch_add(1, Ordering::Relaxed) + 1
}

fn write(mut stream: &TcpStream, pieces: Vec<Piece>) -> io::Result<u64> {
    let mut sent = 0;
    for piece in pieces {
        sent += match piece {
            Piece::Bytes(bytes) => {
                stream.write_all(&bytes)?;
                bytes.len() as u64
            }
            Piece::File {
                mut file,
                start,
                len,
            } => {
                file.seek(SeekFrom::Start(start))?;
                io::copy(&mut file.take(len), &mut stream)?
            }
        };
    }
    Ok(sent)
}

fn send_all(stream: &TcpStream, jobs: Receiver<Job>) {
    let mut is_broken = false;
    for job in jobs {
        let sent = if is_broken {
            Err(io::ErrorKind::BrokenPipe.into())
        } else {
            write(stream, job.pieces)
        };
        is_broken = sent.is_err();
        if let Some(operation) = job.operation.filter(Operation::claim) {
            let (status, moved) = match sent {
                Ok(sent) => (NtStatus::SUCCESS, sent as usize),
                Err(_) => (NtStatus::CONNECTION_INVALID, 0),
            };
            operation.complete(status, &[], moved);
        }
        let disconnects =
            job.disconnects || job.ends.as_ref().is_some_and(|ends| ends.disconnects());
        if disconnects {
            let _ = stream.shutdown(Shutdown::Write);
        }
        if let Some(exchange) = job.ends {
            exchange.finish();
        }
    }
}

fn start_thread(name: &str, body: impl FnOnce() + Send + 'static) -> io::Result<()> {
    let run = move || {
        let _private = Private::enter();
        body();
    };
    rikka_nt_shared::spawn(Builder::new().name(name.to_owned()), run).map(drop)
}

enum Body {
    Sized(u64),
    Chunked(Chunks),
}

impl Body {
    fn new(framing: Framing) -> Self {
        match framing {
            Framing::Empty => Self::Sized(0),
            Framing::Sized(len) => Self::Sized(len),
            Framing::Chunked => Self::Chunked(Chunks::default()),
        }
    }

    fn take(&mut self, buffer: &mut Vec<u8>) -> Result<Vec<u8>, Fault> {
        match self {
            Self::Sized(left) => {
                let len = (*left).min(buffer.len() as u64);
                *left -= len;
                Ok(buffer.drain(..len as usize).collect())
            }
            Self::Chunked(chunks) => {
                let mut body = Vec::new();
                let len = chunks.take(buffer, &mut body)?;
                buffer.drain(..len);
                Ok(body)
            }
        }
    }

    fn is_over(&self) -> bool {
        match self {
            Self::Sized(left) => *left == 0,
            Self::Chunked(chunks) => chunks.are_over(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Seen {
    Something,
    End,
    Wake,
    Nothing,
}

impl Connection {
    pub(crate) fn serve(stream: TcpStream, remote: SocketAddr) -> io::Result<()> {
        stream.set_nodelay(true)?;
        let (jobs, arriving) = channel();
        let stream = Arc::new(stream);
        let connection = Arc::new(Self {
            number: next_number(),
            local: stream.local_addr()?,
            remote,
            stream: stream.clone(),
            wake: eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK)?,
            jobs,
            watch: Mutex::default(),
        });
        KNOWN
            .lock()
            .get_or_insert_default()
            .insert(connection.number, Arc::downgrade(&connection));
        start_thread("rikka-nt-http-out", move || send_all(&stream, arriving))?;
        start_thread("rikka-nt-http-in", move || {
            connection.converse();
            connection.leave();
            if let Some(known) = KNOWN.lock().as_mut() {
                known.remove(&connection.number);
            }
        })
    }

    pub(crate) fn find(number: u64) -> Option<Arc<Self>> {
        KNOWN.lock().as_ref()?.get(&number)?.upgrade()
    }

    pub(crate) fn send(&self, job: Job) {
        if let Err(unsent) = self.jobs.send(job)
            && let Some(operation) = unsent.0.operation.filter(Operation::claim)
        {
            operation.complete(NtStatus::CONNECTION_INVALID, &[], 0);
        }
    }

    pub(crate) fn look_again(&self) {
        let _ = rustix::io::write(&self.wake, &1u64.to_ne_bytes());
    }

    pub(crate) fn cut(&self) {
        let _ = self.stream.shutdown(Shutdown::Both);
    }

    pub(crate) fn when_gone(&self, operation: &Operation) -> Option<Outcome> {
        let mut watch = self.watch.lock();
        if watch.is_gone {
            return Some(Outcome::only(NtStatus::SUCCESS));
        }
        operation.defer();
        watch.waiting.push(operation.clone());
        None
    }

    fn leave(&self) {
        let waiting = {
            let mut watch = self.watch.lock();
            watch.is_gone = true;
            std::mem::take(&mut watch.waiting)
        };
        for operation in waiting {
            if operation.claim() {
                Outcome::only(NtStatus::SUCCESS).complete(&operation);
            }
        }
    }

    fn look(&self, wanted: PollFlags, end: Option<Instant>) -> Seen {
        loop {
            let left = end.map(|end| end.saturating_duration_since(Instant::now()));
            let left = left.and_then(|left| Timespec::try_from(left).ok());
            let mut files = [
                PollFd::new(&self.stream, wanted),
                PollFd::new(&self.wake, PollFlags::IN),
            ];
            match poll(&mut files, left.as_ref()) {
                Ok(0) => return Seen::Nothing,
                Err(rustix::io::Errno::INTR) => continue,
                Err(_) => return Seen::End,
                Ok(_) => {}
            }
            let [stream, wake] = files.map(|file| file.revents());
            if !wake.is_empty() {
                let _ = rustix::io::read(&self.wake, &mut [0u8; 8]);
                return Seen::Wake;
            }
            return if stream.intersects(wanted & PollFlags::IN) {
                Seen::Something
            } else {
                Seen::End
            };
        }
    }

    fn receive(&self, buffer: &mut Vec<u8>, end: Option<Instant>) -> Seen {
        const ONCE: usize = 64 << 10;
        let seen = self.look(PollFlags::IN, end);
        if seen != Seen::Something {
            return seen;
        }
        let len = buffer.len();
        buffer.resize(len + ONCE, 0);
        let read = (&*self.stream).read(&mut buffer[len..]);
        buffer.truncate(len + read.as_ref().copied().unwrap_or(0));
        match read {
            Ok(0) | Err(_) => Seen::End,
            Ok(_) => Seen::Something,
        }
    }

    fn converse(self: &Arc<Self>) {
        let mut buffer = Vec::new();
        loop {
            let end = Some(Instant::now() + PATIENCE);
            let (head, head_len) = loop {
                match Head::parse(&buffer) {
                    Ok(Some(found)) => break found,
                    Ok(None) => {}
                    Err(fault) => return self.refuse(fault.status(), None, &mut buffer),
                }
                if matches!(self.receive(&mut buffer, end), Seen::End | Seen::Nothing) {
                    return;
                }
            };
            buffer.drain(..head_len);
            let exchange = match self.arrange(&head, head_len) {
                Ok(exchange) => exchange,
                Err(status) => return self.refuse(status, Some(&head), &mut buffer),
            };
            if exchange.has_body() {
                self.bring_body(&exchange, &mut buffer);
            }
            self.await_answer(&exchange, &mut buffer);
            if exchange.disconnects() {
                return self.linger(&mut buffer);
            }
        }
    }

    fn arrange(self: &Arc<Self>, head: &Head, head_len: usize) -> Result<Arc<Exchange>, u16> {
        const NOBODY_LISTENS: u16 = 404;
        let framing = head.framing().map_err(Fault::status)?;
        let url = Url::of(head, self.local).map_err(Fault::status)?;
        let (queue, context) = routes::find(&url, self.local.port()).ok_or(NOBODY_LISTENS)?;
        let arrival = Arrival {
            context,
            head: head.clone(),
            head_len,
            url,
            framing,
        };
        let exchange = Arc::new(Exchange::new(next_number(), arrival, &queue, self));
        queue.offer(&exchange)?;
        Ok(exchange)
    }

    fn bring_body(&self, exchange: &Exchange, buffer: &mut Vec<u8>) {
        let mut body = Body::new(exchange.arrival.framing);
        loop {
            match body.take(buffer) {
                Ok(bytes) => exchange.take_in(&bytes),
                Err(_) => return exchange.end_body(Phase::Broken),
            }
            if body.is_over() {
                return exchange.end_body(Phase::Over);
            }
            match self.receive(buffer, Some(Instant::now() + PATIENCE)) {
                Seen::End | Seen::Nothing => {
                    self.leave();
                    return exchange.end_body(Phase::Broken);
                }
                Seen::Wake if exchange.is_finished() && exchange.disconnects() => return,
                Seen::Something | Seen::Wake => {}
            }
        }
    }

    fn await_answer(&self, exchange: &Exchange, buffer: &mut Vec<u8>) {
        let mut is_here = true;
        while !exchange.is_finished() {
            let seen = if exchange.is_tunnel() && is_here {
                exchange.take_in(buffer);
                buffer.clear();
                self.receive(buffer, None)
            } else if is_here {
                self.look(PollFlags::RDHUP, None)
            } else {
                self.look(PollFlags::empty(), None)
            };
            if seen == Seen::End && is_here {
                is_here = false;
                self.leave();
                if exchange.is_tunnel() {
                    exchange.end_body(Phase::Over);
                }
            } else if seen == Seen::End {
                exchange.abort();
            }
        }
    }

    fn refuse(&self, status: u16, head: Option<&Head>, buffer: &mut Vec<u8>) {
        let written = Answer::refusal(status).write(head, Timestamp::now());
        self.send(Job {
            pieces: vec![Piece::Bytes(written.bytes)],
            disconnects: true,
            ..Job::default()
        });
        self.linger(buffer);
    }

    fn linger(&self, buffer: &mut Vec<u8>) {
        let end = Some(Instant::now() + LINGERS);
        while matches!(self.receive(buffer, end), Seen::Something | Seen::Wake) {
            buffer.clear();
        }
    }
}
