use std::borrow::Cow;
use std::collections::VecDeque;
use std::io::{self, ErrorKind, Read, Write};
use std::os::fd::OwnedFd;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Instant;

use alacritty_terminal::event::{Event, EventListener, OnResize, WindowSize};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::Term;
use alacritty_terminal::tty::Pty;
use alacritty_terminal::vte::ansi::Processor;
use rustix::event::{EventfdFlags, PollFd, PollFlags, Timespec, eventfd, poll};
use rustix::io::Errno;
use rustix::process::{Pid, PidfdFlags, pidfd_open};

use crate::clipboard::{ClipboardAccess, Osc52, Requests, Scanner};
use crate::combining::bound_marks;
use crate::palette::Palette;
use crate::proxy::Proxy;
use crate::question::Question;

const CHUNK: usize = 64 << 10;

const LOCKED_READ: usize = u16::MAX as usize;

const LONGEST_CHARACTER: usize = 4;

const UNREAD_REPLIES: usize = 64 << 10;

const WAITING_QUESTIONS: usize = 1024;

const THREAD: &str = "rikka-terminal-pty";

enum Message {
    Input(Cow<'static, [u8]>),
    Reply(Vec<u8>),
    Resize(WindowSize),
    Recolor(Arc<Palette>),
    Shutdown,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Origin {
    Person,
    Terminal,
}

struct Outgoing {
    bytes: Cow<'static, [u8]>,
    origin: Origin,
}

#[derive(Clone)]
pub(crate) struct PtyWriter {
    messages: Sender<Message>,
    wake: Arc<OwnedFd>,
}

impl PtyWriter {
    pub(crate) fn write(&self, bytes: impl Into<Cow<'static, [u8]>>) {
        let bytes = bytes.into();
        if !bytes.is_empty() {
            self.send(Message::Input(bytes));
        }
    }

    fn reply(&self, bytes: Vec<u8>) {
        self.send(Message::Reply(bytes));
    }

    pub(crate) fn resize(&self, size: WindowSize) {
        self.send(Message::Resize(size));
    }

    pub(crate) fn recolor(&self, palette: Arc<Palette>) {
        self.send(Message::Recolor(palette));
    }

    pub(crate) fn shut_down(&self) {
        self.send(Message::Shutdown);
    }

    fn send(&self, message: Message) {
        if self.messages.send(message).is_err() {
            return;
        }
        match rustix::io::write(&self.wake, &1_u64.to_ne_bytes()) {
            Ok(_) | Err(Errno::AGAIN) => {}
            Err(error) => tracing::warn!("failed to wake pty thread: {error}"),
        }
    }
}

pub(crate) fn start(
    pty: Pty,
    term: Arc<FairMutex<Term<Proxy>>>,
    proxy: Proxy,
    access: ClipboardAccess,
    size: WindowSize,
) -> io::Result<PtyWriter> {
    let wake = Arc::new(eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK)?);
    let child = i32::try_from(pty.child().id())
        .ok()
        .and_then(Pid::from_raw)
        .ok_or(ErrorKind::InvalidInput)?;
    let child = pidfd_open(child, PidfdFlags::empty())?;
    let (messages, received) = mpsc::channel();
    let writer = PtyWriter {
        messages,
        wake: Arc::clone(&wake),
    };
    let replying = writer.clone();
    let reader = Reader {
        pty,
        child,
        wake,
        received,
        term,
        proxy,
        parser: Processor::new(),
        scanner: Scanner::new(access.limit_bytes()),
        requests: Requests::new(access, Arc::new(move |bytes| replying.reply(bytes))),
        incoming: vec![0; CHUNK],
        output: Vec::with_capacity(CHUNK),
        sequences: Vec::new(),
        size,
        palette: None,
        questions: VecDeque::new(),
        pending: VecDeque::new(),
        written: 0,
        unread_replies: 0,
        hung_up: false,
    };
    std::thread::Builder::new()
        .name(THREAD.to_owned())
        .spawn(move || reader.run())?;
    Ok(writer)
}

fn cut_character(bytes: &[u8]) -> usize {
    let tail = &bytes[bytes.len().saturating_sub(LONGEST_CHARACTER - 1)..];
    let starts = |byte: &u8| byte & 0xc0 != 0x80;
    let last = &tail[tail.iter().rposition(starts).unwrap_or(tail.len())..];
    match std::str::from_utf8(last) {
        Err(error) if error.error_len().is_none() => last.len(),
        _ => 0,
    }
}

struct Reader {
    pty: Pty,
    child: OwnedFd,
    wake: Arc<OwnedFd>,
    received: Receiver<Message>,
    term: Arc<FairMutex<Term<Proxy>>>,
    proxy: Proxy,
    parser: Processor,
    scanner: Scanner,
    requests: Requests,
    incoming: Vec<u8>,
    output: Vec<u8>,
    sequences: Vec<Osc52>,
    size: WindowSize,
    palette: Option<Arc<Palette>>,
    questions: VecDeque<Question>,
    pending: VecDeque<Outgoing>,
    written: usize,
    unread_replies: usize,
    hung_up: bool,
}

#[derive(Clone, Copy)]
struct Ready {
    woken: bool,
    exited: bool,
    readable: bool,
    writable: bool,
}

impl Reader {
    fn run(mut self) {
        loop {
            let ready = match self.wait() {
                Ok(Some(ready)) => ready,
                Ok(None) => {
                    self.parser.stop_sync(&mut *self.term.lock());
                    self.answer_questions();
                    self.proxy.announce_title();
                    self.proxy.send_event(Event::Wakeup);
                    continue;
                }
                Err(error) => {
                    tracing::warn!("failed to poll pty: {error}");
                    break;
                }
            };
            if ready.woken && !self.take_messages() {
                break;
            }
            if ready.exited {
                self.read();
                self.term.lock().exit();
                self.proxy.send_event(Event::Wakeup);
                break;
            }
            if ready.readable {
                self.read();
            }
            if ready.writable
                && let Err(error) = self.write()
            {
                tracing::warn!("failed to write to pty: {error}");
                break;
            }
        }
    }

    fn wait(&self) -> io::Result<Option<Ready>> {
        let deadline = self.parser.sync_timeout().sync_timeout();
        let mut interest = PollFlags::IN;
        if !self.pending.is_empty() {
            interest |= PollFlags::OUT;
        }
        let mut fds = vec![
            PollFd::new(&*self.wake, PollFlags::IN),
            PollFd::new(&self.child, PollFlags::IN),
        ];
        if !self.hung_up {
            fds.push(PollFd::new(self.pty.file(), interest));
        }
        loop {
            let timeout = deadline.map(|deadline| {
                let left = deadline.saturating_duration_since(Instant::now());
                Timespec::try_from(left).unwrap_or(Timespec {
                    tv_sec: 0,
                    tv_nsec: 0,
                })
            });
            match poll(&mut fds, timeout.as_ref()) {
                Ok(0) => return Ok(None),
                Ok(_) => break,
                Err(Errno::INTR) => {}
                Err(error) => return Err(error.into()),
            }
        }
        let master = fds.get(2).map_or(PollFlags::empty(), PollFd::revents);
        Ok(Some(Ready {
            woken: !fds[0].revents().is_empty(),
            exited: !fds[1].revents().is_empty(),
            readable: master.intersects(PollFlags::IN | PollFlags::HUP | PollFlags::ERR),
            writable: master.contains(PollFlags::OUT),
        }))
    }

    fn take_messages(&mut self) -> bool {
        let mut count = [0_u8; 8];
        let _ = rustix::io::read(&*self.wake, &mut count);
        while let Ok(message) = self.received.try_recv() {
            match message {
                Message::Input(bytes) => self.pending.push_back(Outgoing {
                    bytes,
                    origin: Origin::Person,
                }),
                Message::Reply(bytes) => self.reply(bytes),
                Message::Resize(size) => {
                    self.size = size;
                    self.pty.on_resize(size);
                }
                Message::Recolor(palette) => {
                    self.palette = Some(palette);
                    self.answer_questions();
                }
                Message::Shutdown => return false,
            }
        }
        true
    }

    fn answer_questions(&mut self) {
        let room = WAITING_QUESTIONS.saturating_sub(self.questions.len());
        self.questions
            .extend(self.proxy.take_questions().into_iter().take(room));
        if self.questions.is_empty() {
            return;
        }
        let colors = *self.term.lock().colors();
        while let Some(answer) = self
            .questions
            .front()
            .and_then(|question| question.answer(self.palette.as_deref(), &colors, self.size))
        {
            self.questions.pop_front();
            self.reply(answer.into_bytes());
        }
    }

    fn reply(&mut self, bytes: Vec<u8>) {
        if self.unread_replies >= UNREAD_REPLIES {
            tracing::debug!("dropping a reply the program does not read");
            return;
        }
        self.unread_replies += bytes.len();
        self.pending.push_back(Outgoing {
            bytes: Cow::Owned(bytes),
            origin: Origin::Terminal,
        });
    }

    fn read(&mut self) {
        let mut processed = 0;
        while processed < LOCKED_READ {
            let mut master = self.pty.file();
            let read = match master.read(&mut self.incoming) {
                Ok(0) => break,
                Ok(read) => read,
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                Err(_) => {
                    self.hung_up = true;
                    break;
                }
            };
            self.scanner.feed(
                &self.incoming[..read],
                &mut self.output,
                &mut self.sequences,
            );
            for sequence in self.sequences.drain(..) {
                self.requests.handle(sequence);
            }
            let complete = self.output.len() - cut_character(&self.output);
            {
                let mut term = self.term.lock();
                self.parser.advance(&mut *term, &self.output[..complete]);
                bound_marks(&mut term);
            }
            self.output.drain(..complete);
            self.answer_questions();
            processed += read;
        }
        self.proxy.announce_title();
        if processed > 0 && self.parser.sync_bytes_count() < processed {
            self.proxy.send_event(Event::Wakeup);
        }
    }

    fn write(&mut self) -> io::Result<()> {
        while let Some(Outgoing { bytes, origin }) = self.pending.front() {
            let mut master = self.pty.file();
            match master.write(&bytes[self.written..]) {
                Ok(0) => break,
                Ok(written) => {
                    self.written += written;
                    if self.written == bytes.len() {
                        if *origin == Origin::Terminal {
                            self.unread_replies -= bytes.len();
                        }
                        self.pending.pop_front();
                        self.written = 0;
                    }
                }
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }
}
