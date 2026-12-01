use rikka_sync::Mutex;
use std::any::Any;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use ade_tools::Machine;
use rikka_capture::{Screen, ScreenWindow, Source};
use rikka_input::Chord;
use rikka_prompt::{Facts, Prompt};
use rikka_tool::Function;
use rikka_types::{Modifiers, PointerButton};

use crate::computer_tool;
use crate::display::Display;
use crate::environment::Environment;
use crate::error::{Error, Result, capture};
use crate::frame_stream::FrameStream;
use crate::input::{InputDriver, Point};
use crate::presence::Presence;
use crate::region::Region;
use crate::session::Session;
use crate::shell::Shell;
use crate::shot::{self, Shot};
use crate::status::Status;
use crate::wait;
use crate::watcher::{Event, Watcher};

#[derive(Clone, Debug, Default)]
pub struct Computer {
    inner: Arc<Inner>,
}

#[derive(Debug, Default)]
struct Inner {
    state: Mutex<State>,
    presence: Mutex<Option<Presence>>,
    watcher: Mutex<Option<Watcher>>,
}

#[derive(Debug, Default)]
struct State {
    stream: Option<FrameStream>,
    session: Option<Session>,
}

impl State {
    fn status(&self) -> Status {
        match &self.session {
            Some(session) => Status::open(session.display(), self.stream.is_some()),
            None => Status::default(),
        }
    }

    fn running(&mut self) -> Result<&mut Session> {
        let session = self.session.as_mut().ok_or(Error::NotRunning)?;
        if !session.is_running() {
            return Err(Error::Stopped);
        }
        Ok(session)
    }

    fn stop(&mut self) {
        self.stream = None;
        self.session = None;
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
        *self.inner.watcher.lock() = Some(Watcher::new(Arc::new(on_event)));
    }

    #[must_use]
    pub fn status(&self) -> Status {
        self.inner.state.lock().status()
    }

    pub fn start(&self, display: Display, shell: Shell) -> Result<Status> {
        let mut state = self.inner.state.lock();
        if state.session.as_mut().is_some_and(Session::is_running) {
            return Ok(state.status());
        }

        state.stop();
        *self.inner.presence.lock() = None;
        self.notify(Event::Status(state.status()));

        let session = state.session.insert(Session::start(display, shell)?);
        *self.inner.presence.lock() = Some(session.presence());
        let watcher = self.inner.watcher.lock().clone();
        if let Some(watcher) = watcher {
            state.stream = Some(FrameStream::start(session.socket(), watcher));
        }
        let status = state.status();
        self.notify(Event::Status(status));
        Ok(status)
    }

    pub fn close(&self) {
        let mut state = self.inner.state.lock();
        state.stop();
        *self.inner.presence.lock() = None;
        self.notify(Event::Status(state.status()));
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

    #[must_use]
    pub fn environment(&self) -> Option<Environment> {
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
        action(self.inner.state.lock().running()?)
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

impl Machine for Computer {
    fn tool(&self, prompt: &Prompt, facts: &Facts) -> ade_tools::Result<Function> {
        computer_tool::declare(self, prompt, facts)
    }

    fn isolated(&self) -> Arc<dyn Machine> {
        Arc::new(Computer::new())
    }

    fn enter(&self, command: &mut Command) {
        if let Some(environment) = self.environment() {
            environment.apply(command);
        }
    }
}
