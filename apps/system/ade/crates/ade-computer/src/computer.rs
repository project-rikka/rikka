use std::any::Any;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Weak};
use std::time::Duration;

use ade_tools::{Entry, Machine};
use rikka_capture::{Screen, ScreenWindow, Source};
use rikka_input::Chord;
use rikka_prompt::{Facts, Prompt};
use rikka_sync::{Condvar, Mutex, MutexGuard};
use rikka_tool::Function;
use rikka_types::{Modifiers, PointerButton};
use rikka_worker::EventNotifier;

use crate::computer_tool;
use crate::display::Display;
use crate::environment::Environment;
use crate::error::{Error, Result, capture};
use crate::frame_stream::FrameStream;
use crate::input::{InputDriver, Point};
use crate::presence::Presence;
use crate::region::Region;
use crate::session::Session;
use crate::shot::{self, Shot};
use crate::status::Status;
use crate::supervisor::{Activity, Supervised, Supervisor};
use crate::wait;
use crate::watcher::{Event, Watcher};

#[derive(Clone, Debug, Default)]
pub struct Computer {
    inner: Arc<Inner>,
}

#[derive(Debug)]
pub struct Hold {
    inner: Weak<Inner>,
}

#[derive(Debug, Default)]
struct Inner {
    state: Mutex<State>,
    settled: Condvar,
    holds: AtomicUsize,
    alarm: Mutex<Option<EventNotifier>>,
    presence: Mutex<Option<Presence>>,
    watcher: Mutex<Option<Watcher>>,
}

#[derive(Debug, Default)]
struct State {
    power: Power,
    boots: u64,
}

#[derive(Debug, Default)]
enum Power {
    #[default]
    Off,
    Starting {
        retrying: Option<String>,
    },
    On(Box<Running>),
    Failed(String),
}

#[derive(Debug)]
struct Running {
    stream: Option<FrameStream>,
    supervisor: Supervisor,
    session: Session,
    boot: u64,
    windows: bool,
}

enum Phase {
    Ready,
    Starting { retrying: Option<String> },
    Down,
    Failed(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Retry {
    AfterFailure,
    Never,
}

impl State {
    fn status(&self) -> Status {
        match &self.power {
            Power::On(running) => Status::open(
                running.session.display(),
                running.stream.is_some(),
                running.windows,
            ),
            Power::Off | Power::Starting { .. } | Power::Failed(_) => Status::default(),
        }
    }

    fn phase(&self) -> Phase {
        match &self.power {
            Power::On(running) if running.session.is_running() => Phase::Ready,
            Power::Starting { retrying } => Phase::Starting {
                retrying: retrying.clone(),
            },
            Power::Failed(reason) => Phase::Failed(reason.clone()),
            Power::Off | Power::On(_) => Phase::Down,
        }
    }

    fn session(&mut self) -> Result<&mut Session> {
        match &mut self.power {
            Power::On(running) => Ok(&mut running.session),
            Power::Off | Power::Starting { .. } | Power::Failed(_) => Err(Error::NotRunning),
        }
    }

    fn running(&mut self, boot: u64) -> Option<&mut Running> {
        match &mut self.power {
            Power::On(running) if running.boot == boot => Some(running.as_mut()),
            _ => None,
        }
    }
}

impl Computer {
    #[must_use]
    pub fn new() -> Computer {
        Computer::default()
    }

    #[must_use]
    pub fn of(machine: &dyn Machine) -> Option<&Computer> {
        let machine: &dyn Any = machine;
        machine.downcast_ref::<Computer>()
    }

    pub fn watch(&self, on_event: impl Fn(Event) + Send + Sync + 'static) {
        let watcher = Watcher::new(Arc::new(on_event));
        *self.inner.watcher.lock() = Some(watcher.clone());
        let mut state = self.inner.state.lock();
        if let Power::On(running) = &mut state.power
            && running.stream.is_none()
        {
            running.stream = Some(FrameStream::start(running.session.socket(), watcher));
            let status = state.status();
            self.notify(Event::Status(status));
        }
    }

    #[must_use]
    pub fn status(&self) -> Status {
        self.inner.state.lock().status()
    }

    pub fn hold(&self) -> Hold {
        let hold = self.held();
        let computer = self.clone();
        let spawned = boot_thread(move || {
            let mut state = computer.inner.state.lock();
            if !matches!(state.phase(), Phase::Down | Phase::Failed(_)) {
                return;
            }
            let boot = computer.begin(&mut state);
            drop(state);
            computer.booted(boot, Session::start(Display::default()));
        });
        if let Err(error) = spawned {
            tracing::warn!(%error, "failed to start the machine in the background");
        }
        hold
    }

    pub fn screenshot(&self) -> Result<Shot> {
        let (socket, size) = self.capture_target()?;
        shot::screenshot(&socket, size)
    }

    pub fn zoom(&self, region: Region) -> Result<Shot> {
        let (socket, size) = self.capture_target()?;
        shot::zoom(&socket, size, region)
    }

    pub fn cursor_position(&self) -> Result<Point> {
        self.with_input(|input| Ok(input.position()))
    }

    pub fn move_to(&self, x: u32, y: u32) -> Result<()> {
        self.with_input(|input| input.move_to(x, y))
    }

    pub fn click(
        &self,
        button: PointerButton,
        count: u32,
        modifiers: Modifiers,
        at: Option<Point>,
    ) -> Result<()> {
        self.with_input(|input| input.click(button, count, modifiers, at))
    }

    pub fn press(&self, button: PointerButton, at: Option<Point>) -> Result<()> {
        self.with_input(|input| input.press(button, at))
    }

    pub fn release(&self, button: PointerButton, at: Option<Point>) -> Result<()> {
        self.with_input(|input| input.release(button, at))
    }

    pub fn drag(&self, button: PointerButton, to: Point, modifiers: Modifiers) -> Result<()> {
        self.with_input(|input| input.drag(button, to, modifiers))
    }

    pub fn scroll(&self, dx: f64, dy: f64, modifiers: Modifiers, at: Option<Point>) -> Result<()> {
        self.with_input(|input| input.scroll(dx, dy, modifiers, at))
    }

    pub fn hold_modifiers(&self, modifiers: Modifiers) -> Result<()> {
        self.with_input(|input| input.hold_modifiers(modifiers))
    }

    pub fn key(&self, chord: Chord) -> Result<()> {
        self.with_input(|input| input.key(chord))
    }

    pub fn hold_key(&self, chord: Chord, duration: Duration) -> Result<()> {
        self.with_input(|input| input.hold_key(chord, duration))
    }

    pub fn type_text(&self, text: &str) -> Result<()> {
        self.with_input(|input| input.type_text(text))
    }

    pub fn launch(&self, command: &str) -> Result<u32> {
        self.with_session(|session| session.launch(command))
    }

    pub fn windows(&self) -> Result<Vec<ScreenWindow>> {
        self.with_session(|session| session.windows())
    }

    pub fn wait_for_window(
        &self,
        matches: impl Fn(&ScreenWindow) -> bool,
        timeout: Duration,
    ) -> Result<ScreenWindow> {
        wait::wait_for_window(self.screen()?, &matches, timeout)
    }

    pub fn wait_idle(&self, timeout: Duration) -> Result<()> {
        wait::wait_idle(self.screen()?, &Source::FirstOutput, timeout)
    }

    fn held(&self) -> Hold {
        self.inner.holds.fetch_add(1, Ordering::AcqRel);
        self.inner.sound_alarm();
        Hold {
            inner: Arc::downgrade(&self.inner),
        }
    }

    fn begin(&self, state: &mut State) -> u64 {
        let retrying = match &state.power {
            Power::Failed(reason) => Some(reason.clone()),
            Power::Off | Power::Starting { .. } | Power::On(_) => None,
        };
        state.boots += 1;
        state.power = Power::Starting { retrying };
        *self.inner.presence.lock() = None;
        *self.inner.alarm.lock() = None;
        state.boots
    }

    fn boot(&self, state: &mut State) {
        let boot = self.begin(state);
        let computer = self.clone();
        let spawned =
            boot_thread(move || computer.booted(boot, Session::start(Display::default())));
        if let Err(error) = spawned {
            state.power = Power::Failed(Error::Spawn(error).to_string());
            self.inner.settled.notify_all();
        }
    }

    fn booted(&self, boot: u64, started: Result<Session>) {
        let mut state = self.inner.state.lock();
        if state.boots != boot || !matches!(state.power, Power::Starting { .. }) {
            return;
        }
        match started.and_then(|session| self.supervise(session, boot)) {
            Ok(running) => {
                *self.inner.presence.lock() = Some(running.session.presence());
                *self.inner.alarm.lock() = Some(running.supervisor.alarm());
                state.power = Power::On(Box::new(running));
            }
            Err(error) => {
                tracing::warn!(%error, "failed to start the machine");
                state.power = Power::Failed(error.to_string());
            }
        }
        self.inner.settled.notify_all();
        let status = state.status();
        self.notify(Event::Status(status));
    }

    fn supervise(&self, session: Session, boot: u64) -> Result<Running> {
        let steward = Steward {
            inner: Arc::downgrade(&self.inner),
            boot,
        };
        let supervisor = Supervisor::start(&session.socket(), steward)?;
        let watcher = self.inner.watcher.lock().clone();
        Ok(Running {
            stream: watcher.map(|watcher| FrameStream::start(session.socket(), watcher)),
            supervisor,
            session,
            boot,
            windows: false,
        })
    }

    fn ready(&self, retry: Retry) -> Result<MutexGuard<'_, State>> {
        let mut state = self.inner.state.lock();
        let mut booted = false;
        loop {
            match state.phase() {
                Phase::Ready => return Ok(state),
                Phase::Starting {
                    retrying: Some(reason),
                } if retry == Retry::Never => return Err(Error::Unavailable(reason)),
                Phase::Starting { .. } => state = self.inner.settled.wait(state),
                Phase::Failed(reason) if booted || retry == Retry::Never => {
                    return Err(Error::Unavailable(reason));
                }
                Phase::Down if booted => return Err(Error::Stopped),
                Phase::Down | Phase::Failed(_) => {
                    self.boot(&mut state);
                    booted = true;
                }
            }
        }
    }

    fn stop(&self, boot: u64, when: impl FnOnce(&Running) -> bool) -> bool {
        let mut state = self.inner.state.lock();
        if !state.running(boot).is_some_and(|running| when(running)) {
            return false;
        }
        let ended = std::mem::take(&mut state.power);
        *self.inner.presence.lock() = None;
        *self.inner.alarm.lock() = None;
        let status = state.status();
        self.notify(Event::Status(status));
        drop(state);
        drop(ended);
        true
    }

    fn environment(&self) -> Option<Environment> {
        self.inner
            .presence
            .lock()
            .as_ref()
            .and_then(Presence::environment)
    }

    fn notify(&self, event: Event) {
        let watcher = self.inner.watcher.lock().clone();
        if let Some(watcher) = watcher {
            watcher.notify(event);
        }
    }

    fn with_session<T>(&self, action: impl FnOnce(&mut Session) -> Result<T>) -> Result<T> {
        action(self.ready(Retry::AfterFailure)?.session()?)
    }

    fn screen(&self) -> Result<Screen> {
        let socket = self.with_session(|session| Ok(session.socket()))?;
        Screen::connect_to(&socket).map_err(capture)
    }

    fn capture_target(&self) -> Result<(PathBuf, Point)> {
        self.with_session(|session| Ok((session.socket(), session.display().capture_size())))
    }

    fn with_input<T>(&self, action: impl FnOnce(&mut InputDriver) -> Result<T>) -> Result<T> {
        self.with_session(|session| action(session.input()))
    }
}

impl Inner {
    fn sound_alarm(&self) {
        let alarm = self.alarm.lock().clone();
        if let Some(alarm) = alarm
            && let Err(error) = alarm.notify()
        {
            tracing::debug!(%error, "failed to wake the machine's supervisor");
        }
    }

    fn is_held(&self) -> bool {
        self.holds.load(Ordering::Acquire) > 0
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        if let Some(inner) = self.inner.upgrade() {
            inner.holds.fetch_sub(1, Ordering::AcqRel);
            inner.sound_alarm();
        }
    }
}

struct Steward {
    inner: Weak<Inner>,
    boot: u64,
}

impl Steward {
    fn computer(&self) -> Option<Computer> {
        self.inner.upgrade().map(|inner| Computer { inner })
    }
}

impl Supervised for Steward {
    fn observe(&self, windows: bool) -> Option<Activity> {
        let computer = self.computer()?;
        let mut state = computer.inner.state.lock();
        let running = state.running(self.boot)?;
        if running.windows != windows {
            running.windows = windows;
            let status = state.status();
            computer.notify(Event::Status(status));
        }
        Some(match windows || computer.inner.is_held() {
            true => Activity::Busy,
            false => Activity::Idle,
        })
    }

    fn expire(&self) -> bool {
        self.computer().is_some_and(|computer| {
            let held = || computer.inner.is_held();
            computer.stop(self.boot, |running| !running.windows && !held())
        })
    }

    fn lose(&self) -> bool {
        self.computer()
            .is_some_and(|computer| computer.stop(self.boot, |_| true))
    }
}

fn boot_thread(boot: impl FnOnce() + Send + 'static) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("rikka-computer-boot".into())
        .spawn(boot)
        .map(drop)
}

struct Visit {
    _hold: Hold,
    environment: Environment,
    unavailable: Option<String>,
}

impl Entry for Visit {
    fn apply(&self, command: &mut Command) {
        self.environment.apply(command);
    }

    fn unavailable(&self) -> Option<&str> {
        self.unavailable.as_deref()
    }
}

impl Machine for Computer {
    fn tool(&self, prompt: &Prompt, facts: &Facts) -> ade_tools::Result<Function> {
        computer_tool::declare(self, prompt, facts)
    }

    fn isolated(&self) -> Arc<dyn Machine> {
        Arc::new(Computer::new())
    }

    fn enter(&self) -> Box<dyn Entry> {
        let hold = self.held();
        let reached = match self.environment() {
            Some(environment) => Ok(environment),
            None => self
                .ready(Retry::Never)
                .map(drop)
                .and_then(|()| self.environment().ok_or(Error::Stopped)),
        };
        Box::new(match reached {
            Ok(environment) => Visit {
                _hold: hold,
                environment,
                unavailable: None,
            },
            Err(error) => Visit {
                _hold: hold,
                environment: Environment::default(),
                unavailable: Some(format!("{error}; programs run without a display")),
            },
        })
    }
}
