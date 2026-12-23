use std::any::Any;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, OnceLock, Weak};
use std::time::Duration;

use ade_tools::{Entry, Machine};
use ade_turns::Turns;
use rikka_capture::{Screen, ScreenWindow, Source};
use rikka_input::Chord;
use rikka_prompt::{Facts, Prompt};
use rikka_sync::{Condvar, Mutex, MutexGuard};
use rikka_tool::Function;
use rikka_types::{Modifiers, PointerButton};

use crate::bus::MachineBus;
use crate::computer_tool;
use crate::display::Display;
use crate::environment::Environment;
use crate::error::{Error, Result, capture};
use crate::frame_stream::FrameStream;
use crate::input::{InputDriver, Point};
use crate::region::Region;
use crate::session::Session;
use crate::shot::{self, Shot};
use crate::sockets::Sockets;
use crate::status::Status;
use crate::steward::{Duty, Steward, Stewarded};
use crate::wait;
use crate::watcher::{Event, Watcher};

#[derive(Clone, Debug, Default)]
pub struct Computer {
    inner: Arc<Inner>,
}

#[derive(Debug, Default)]
struct Inner {
    state: Mutex<State>,
    settled: Condvar,
    watcher: Watcher,
    turns: Turns,
    tool: OnceLock<String>,
}

#[derive(Debug, Default)]
struct State {
    armed: Option<Armed>,
    power: Power,
    boots: u64,
}

#[derive(Debug)]
struct Armed {
    environment: Environment,
    bus: Arc<MachineBus>,
    steward: Steward,
}

#[derive(Debug, Default)]
enum Power {
    #[default]
    Off,
    Starting(Display),
    On(Box<Running>),
    Failed(String),
}

#[derive(Debug)]
struct Running {
    stream: Option<FrameStream>,
    session: Session,
    boot: u64,
    windows: bool,
}

impl State {
    fn status(&self) -> Status {
        match &self.power {
            Power::On(running) => Status::open(
                running.session.display(),
                running.stream.is_some(),
                running.windows,
            ),
            Power::Off | Power::Starting(_) | Power::Failed(_) => Status::default(),
        }
    }

    fn running(&mut self, boot: u64) -> Option<&mut Running> {
        match &mut self.power {
            Power::On(running) if running.boot == boot => Some(running.as_mut()),
            _ => None,
        }
    }

    fn wake(&self) {
        if let Some(armed) = &self.armed {
            armed.steward.wake();
        }
    }

    fn reset_bus(&self) -> Option<Arc<MachineBus>> {
        let armed = self.armed.as_ref()?;
        armed.bus.reset();
        Some(Arc::clone(&armed.bus))
    }
}

fn stop(ended: Power, resetting: Option<Arc<MachineBus>>) {
    drop(ended);
    if let Some(bus) = resetting {
        bus.wait_for_resets();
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
        self.inner.watcher.set(Arc::new(on_event));
        let mut state = self.inner.state.lock();
        if let Power::On(running) = &mut state.power
            && running.stream.is_none()
        {
            running.stream = Some(FrameStream::start(
                running.session.socket(),
                self.inner.watcher.clone(),
            ));
        }
        self.inner.watcher.notify(Event::Status(state.status()));
    }

    /// Who is using the screen; the agent waits while the person does.
    #[must_use]
    pub fn turns(&self) -> &Turns {
        &self.inner.turns
    }

    #[must_use]
    pub fn status(&self) -> Status {
        self.inner.state.lock().status()
    }

    pub fn start(&self, display: Display) -> Result<Status> {
        let state = self.ready(display)?;
        match &state.power {
            Power::On(running) if running.session.display() != display => {
                Err(Error::Running(running.session.display()))
            }
            _ => Ok(state.status()),
        }
    }

    pub fn close(&self) -> bool {
        let mut state = self.inner.state.lock();
        let ended = std::mem::take(&mut state.power);
        let closed = matches!(ended, Power::On(_) | Power::Starting(_));
        self.inner.settled.notify_all();
        self.inner.watcher.notify(Event::Status(state.status()));
        let resetting = closed.then(|| state.reset_bus()).flatten();
        state.wake();
        drop(state);
        stop(ended, resetting);
        closed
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

    pub(crate) fn name_tool(&self, name: &str) {
        if self.inner.tool.set(name.to_owned()).is_err() {
            tracing::trace!("the computer tool keeps its first name");
        }
    }

    fn arm<'s>(&self, state: &'s mut State) -> Result<&'s Armed> {
        match state.armed {
            Some(ref armed) => Ok(armed),
            None => Ok(state.armed.insert(self.armed()?)),
        }
    }

    fn armed(&self) -> Result<Armed> {
        let sockets = Arc::new(Sockets::claim()?);
        let environment = sockets.environment();
        let bus = Arc::new(MachineBus::start(Arc::clone(&sockets))?);
        let steward = Steward::start(
            sockets,
            Arc::clone(&bus),
            Stewardship {
                inner: Arc::downgrade(&self.inner),
            },
        )?;
        Ok(Armed {
            environment,
            bus,
            steward,
        })
    }

    fn ready(&self, display: Display) -> Result<MutexGuard<'_, State>> {
        let mut state = self.inner.state.lock();
        self.arm(&mut state)?;
        let mut requested = false;
        loop {
            match &state.power {
                Power::On(running) if running.session.is_running() => return Ok(state),
                Power::Starting(_) => state = self.inner.settled.wait(state),
                Power::Failed(reason) if requested => {
                    return Err(Error::Unavailable(reason.clone()));
                }
                Power::Off | Power::On(_) if requested => return Err(Error::Stopped),
                Power::Off | Power::On(_) | Power::Failed(_) => {
                    begin(&mut state, display);
                    requested = true;
                }
            }
        }
    }

    fn news_since(&self, boots: u64) -> Option<String> {
        let state = self.inner.state.lock();
        if state.boots == boots {
            return None;
        }
        let tool = self.inner.tool.get().map_or("", String::as_str);
        match &state.power {
            Power::On(_) => Some(format!(
                "(a program connected to this conversation's screen, so its machine started; \
                 check it with `{tool}` and `close` it when you are done)"
            )),
            Power::Starting(_) => Some(
                "(this conversation's machine is starting for a program that connected to its screen)"
                    .to_owned(),
            ),
            Power::Failed(reason) => Some(format!(
                "(this conversation's machine failed to start for a program that connected to its screen: {reason})"
            )),
            Power::Off => None,
        }
    }

    fn with_session<T>(&self, action: impl FnOnce(&mut Session) -> Result<T>) -> Result<T> {
        let mut state = self.ready(Display::default())?;
        match &mut state.power {
            Power::On(running) => action(&mut running.session),
            Power::Off | Power::Starting(_) | Power::Failed(_) => Err(Error::Stopped),
        }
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

fn begin(state: &mut State, display: Display) {
    state.boots += 1;
    state.power = Power::Starting(display);
    state.wake();
}

struct Stewardship {
    inner: Weak<Inner>,
}

impl Stewarded for Stewardship {
    fn duty(&self) -> Option<Duty> {
        let inner = self.inner.upgrade()?;
        let state = inner.state.lock();
        Some(match &state.power {
            Power::Off | Power::Failed(_) => Duty::Listen,
            Power::Starting(display) => Duty::Boot {
                display: *display,
                boot: state.boots,
            },
            Power::On(running) => Duty::Watch {
                socket: running.session.socket(),
                boot: running.boot,
            },
        })
    }

    fn activate(&self) {
        let Some(inner) = self.inner.upgrade() else {
            return;
        };
        let mut state = inner.state.lock();
        if matches!(state.power, Power::Off | Power::Failed(_)) {
            begin(&mut state, Display::default());
        }
    }

    fn booted(&self, boot: u64, started: Result<Session>) {
        let Some(inner) = self.inner.upgrade() else {
            return;
        };
        let mut state = inner.state.lock();
        if state.boots != boot || !matches!(state.power, Power::Starting(_)) {
            drop(state);
            drop(started);
            return;
        }
        state.power = match started {
            Ok(session) => Power::On(Box::new(Running {
                stream: inner
                    .watcher
                    .is_set()
                    .then(|| FrameStream::start(session.socket(), inner.watcher.clone())),
                session,
                boot,
                windows: false,
            })),
            Err(error) => {
                tracing::warn!(%error, "failed to start the machine");
                Power::Failed(error.to_string())
            }
        };
        inner.settled.notify_all();
        inner.watcher.notify(Event::Status(state.status()));
    }

    fn observe(&self, boot: u64, windows: bool) {
        let Some(inner) = self.inner.upgrade() else {
            return;
        };
        let mut state = inner.state.lock();
        let Some(running) = state.running(boot) else {
            return;
        };
        if running.windows != windows {
            running.windows = windows;
            inner.watcher.notify(Event::Status(state.status()));
        }
    }

    fn lose(&self, boot: u64) {
        let Some(inner) = self.inner.upgrade() else {
            return;
        };
        let mut state = inner.state.lock();
        if state.running(boot).is_none() {
            return;
        }
        let ended = std::mem::take(&mut state.power);
        inner.watcher.notify(Event::Status(state.status()));
        let resetting = state.reset_bus();
        drop(state);
        stop(ended, resetting);
    }

    fn retire(&self, reason: String) {
        let Some(inner) = self.inner.upgrade() else {
            return;
        };
        let mut state = inner.state.lock();
        let retired = state.armed.take();
        let ended = std::mem::replace(&mut state.power, Power::Failed(reason));
        inner.settled.notify_all();
        inner.watcher.notify(Event::Status(state.status()));
        drop(state);
        drop(ended);
        drop(retired);
    }
}

struct Visit {
    computer: Computer,
    boots: u64,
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

    fn news(&self) -> Option<String> {
        self.computer.news_since(self.boots)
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
        let mut state = self.inner.state.lock();
        let boots = state.boots;
        let (environment, unavailable) = match self.arm(&mut state) {
            Ok(armed) => (armed.environment.clone(), None),
            Err(error) => (
                Environment::detached(),
                Some(format!("{error}; programs run without a display")),
            ),
        };
        Box::new(Visit {
            computer: self.clone(),
            boots,
            environment,
            unavailable,
        })
    }
}
