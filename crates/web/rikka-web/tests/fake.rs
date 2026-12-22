use std::fs;
use std::os::fd::{OwnedFd, RawFd};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use rikka_engine_protocol::messages::{
    Answer, Devtools, FromEngine, OpenTab, Ready, Request, TabChanged, TabOpened, TabState,
    ToEngine, WindowOpened, from_engine, request, to_engine, window_opened,
};
use rikka_engine_protocol::{Inbox, Packet, Queue, Receipt};
use rikka_sync::Mutex;
use rikka_web::Runtime;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::fs::{CWD, Mode, mkfifoat};
use rustix::process::{
    Pid, PidfdFlags, PidfdGetfdFlags, Signal, pidfd_getfd, pidfd_open, pidfd_send_signal,
};
use serde_json::{Value, json};

use crate::support::{PATIENCE, headless};

const HANDOFF: &str = "handoff";

static INSTALLED: OnceLock<PathBuf> = OnceLock::new();
static STARTING: Mutex<()> = Mutex::new(());

pub(crate) struct FakeEngine {
    process: OwnedFd,
    socket: OwnedFd,
    inbox: Inbox,
    queue: Queue<FromEngine>,
}

impl FakeEngine {
    pub(crate) fn start() -> (Runtime, FakeEngine) {
        let handoff = install();
        let _starting = STARTING.lock();
        let runtime = Runtime::builder()
            .gpu(headless())
            .start()
            .expect("the runtime starts the fake engine");
        let report = fs::read_to_string(handoff).expect("the fake engine reports itself");
        let (pid, socket) = report
            .trim()
            .split_once(' ')
            .expect("a process and a socket");
        let pid = pid.parse().ok().and_then(Pid::from_raw).expect("a process");
        let socket: RawFd = socket.parse().expect("a socket");
        let process = pidfd_open(pid, PidfdFlags::empty()).expect("the fake engine is watched");
        let engine = FakeEngine {
            socket: pidfd_getfd(&process, socket, PidfdGetfdFlags::empty())
                .expect("the fake engine's socket is borrowed"),
            process,
            inbox: Inbox::default(),
            queue: Queue::default(),
        };
        (runtime, engine)
    }

    pub(crate) fn ready() -> (Runtime, FakeEngine) {
        let (runtime, mut engine) = FakeEngine::start();
        engine.send(from_engine::Message::Ready(Ready {}));
        (runtime, engine)
    }

    pub(crate) fn send(&mut self, message: from_engine::Message) {
        self.queue
            .push(Packet::new(FromEngine {
                message: Some(message),
            }))
            .expect("the message is queued");
        self.queue
            .flush(&self.socket)
            .expect("the runtime hears the fake engine");
    }

    fn receive(&mut self) -> to_engine::Message {
        loop {
            match self.inbox.receive::<ToEngine>(&self.socket) {
                Ok(Receipt::Packet(packet)) => {
                    if let Some(message) = packet.message.message {
                        return message;
                    }
                }
                Ok(Receipt::Drained) => {
                    let timeout = Timespec::try_from(PATIENCE).expect("patience fits a timespec");
                    let mut readable = [PollFd::new(&self.socket, PollFlags::IN)];
                    let ready = poll(&mut readable, Some(&timeout)).expect("the socket is watched");
                    assert!(ready > 0, "the runtime sent nothing in time");
                }
                Ok(Receipt::Closed) => panic!("the runtime closed the socket"),
                Err(error) => panic!("the runtime sent no packet: {error}"),
            }
        }
    }

    pub(crate) fn next<T>(&mut self, mut pick: impl FnMut(to_engine::Message) -> Option<T>) -> T {
        loop {
            let message = self.receive();
            if let to_engine::Message::Devtools(Devtools { message }) = &message {
                self.answer_devtools(message);
            }
            if let Some(picked) = pick(message) {
                return picked;
            }
        }
    }

    fn answer_devtools(&mut self, call: &str) {
        let call: Value = serde_json::from_str(call).expect("a DevTools call");
        let result = match call["method"].as_str() {
            Some("Target.attachToTarget") => json!({ "sessionId": call["params"]["targetId"] }),
            _ => json!({}),
        };
        self.send(from_engine::Message::Devtools(Devtools {
            message: json!({ "id": call["id"], "result": result }).to_string(),
        }));
    }

    pub(crate) fn asked_tab(&mut self) -> OpenTab {
        self.next(|message| match message {
            to_engine::Message::OpenTab(open) => Some(open),
            _ => None,
        })
    }

    pub(crate) fn window(&mut self, window: i32, kind: window_opened::Kind, key: u32) {
        self.send(from_engine::Message::WindowOpened(WindowOpened {
            window,
            kind: kind.into(),
            window_key: key,
            width: 400,
            height: 300,
            ..WindowOpened::default()
        }));
    }

    pub(crate) fn open_tab(&mut self, opened: TabOpened) {
        self.send(from_engine::Message::TabOpened(TabOpened {
            target: format!("target-{}", opened.tab),
            view: u32::try_from(opened.tab).expect("a view"),
            ..opened
        }));
    }

    pub(crate) fn open(&mut self, tab: i32) {
        let request = self.asked_tab().request;
        self.open_tab(TabOpened {
            tab,
            request,
            ..TabOpened::default()
        });
    }

    pub(crate) fn change(&mut self, tab: i32, state: TabState) {
        self.send(from_engine::Message::TabChanged(TabChanged {
            tab,
            state: Some(state),
            ..TabChanged::default()
        }));
    }

    pub(crate) fn ask(&mut self, tab: i32, request: u32, content: request::Content) {
        self.send(from_engine::Message::Request(Request {
            request,
            tab,
            content: Some(content),
        }));
    }

    pub(crate) fn answer(&mut self) -> Answer {
        self.next(|message| match message {
            to_engine::Message::Answer(answer) => Some(answer),
            _ => None,
        })
    }
}

impl Drop for FakeEngine {
    fn drop(&mut self) {
        let _ = pidfd_send_signal(&self.process, Signal::KILL);
    }
}

fn install() -> &'static Path {
    INSTALLED.get_or_init(|| {
        let folder = tempfile::tempdir()
            .expect("a folder for the fake engine")
            .keep();
        let handoff = folder.join(HANDOFF);
        mkfifoat(CWD, &handoff, Mode::RUSR | Mode::WUSR).expect("the fake engine's handoff");
        let program = folder.join("chrome");
        let script = format!(
            "#!/bin/sh\necho \"$$ $RIKKA_ENGINE_SOCKET\" > '{}'\nexec sleep 60\n",
            handoff.display()
        );
        fs::write(&program, script).expect("the fake engine is written");
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755))
            .expect("the fake engine is executable");
        unsafe { std::env::set_var("RIKKA_CHROMIUM_PATH", &folder) };
        handoff
    })
}
