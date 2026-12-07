use futures_util::Stream;
use rikka_bus::{Apply, Monitor, Refused, Refusing, Service};

use crate::event::Event;
use crate::session::{Displays, Request};

const BACKLIGHT_LOWEST: f32 = 0.01;
const KEYBOARD_STEPS: u32 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Backlight,
    Ddc,
}

impl Control {
    #[must_use]
    pub fn lowest(self) -> f32 {
        match self {
            Control::Backlight => BACKLIGHT_LOWEST,
            Control::Ddc => 0.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Display {
    pub id: String,
    pub connector: String,
    pub name: Option<String>,
    pub control: Control,
    pub level: f32,
}

impl Display {
    #[must_use]
    pub fn is_on(&self, output: &str) -> bool {
        output == self.connector || output == self.id
    }

    #[must_use]
    pub fn stepped(&self, steps: f32, step: f32) -> f32 {
        (((self.level / step).round() + steps) * step).clamp(self.control.lowest(), 1.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keyboard {
    pub level: u32,
    pub maximum: u32,
    pub lit: u32,
}

impl Keyboard {
    #[must_use]
    pub fn fraction(self) -> f32 {
        match self.maximum {
            0 => 0.0,
            maximum => self.level as f32 / maximum as f32,
        }
    }

    #[must_use]
    pub fn stepped(self, steps: i32) -> u32 {
        let step = i64::from(((self.maximum + 1) / KEYBOARD_STEPS).max(1));
        let level = i64::from(self.level) + i64::from(steps) * step;
        u32::try_from(level.clamp(0, i64::from(self.maximum))).unwrap_or(self.maximum)
    }

    #[must_use]
    pub fn toggled(self) -> u32 {
        match self.level {
            0 => self.lit.clamp(1, self.maximum.max(1)),
            _ => 0,
        }
    }

    pub(crate) fn at(self, level: u32) -> Keyboard {
        let level = level.min(self.maximum);
        Keyboard {
            level,
            lit: match level {
                0 => self.lit,
                lit => lit,
            },
            ..self
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Display(String),
    Keyboard,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub displays: Vec<Display>,
    pub keyboard: Option<Keyboard>,
    pub error: Option<Refused<Action>>,
}

impl State {
    #[must_use]
    pub fn display(&self, id: &str) -> Option<&Display> {
        self.displays.iter().find(|display| display.id == id)
    }

    #[must_use]
    pub fn on_output(&self, output: &str) -> Option<&Display> {
        self.displays.iter().find(|display| display.is_on(output))
    }

    #[must_use]
    pub fn panel(&self) -> Option<&Display> {
        self.displays
            .iter()
            .find(|display| display.control == Control::Backlight)
    }

    fn level(&mut self, id: &str, level: f32) -> bool {
        self.displays
            .iter_mut()
            .find(|display| display.id == id)
            .is_some_and(|display| display.level.apply(level))
    }
}

impl Refusing for State {
    type Action = Action;

    fn refused(&mut self) -> &mut Option<Refused<Action>> {
        &mut self.error
    }
}

impl Apply<Event> for State {
    fn apply(&mut self, event: Event) -> bool {
        match event {
            Event::Displays(displays) => self.displays.apply(displays),
            Event::Level { id, level } => self.level(&id, level),
            Event::Keyboard(keyboard) => self.keyboard.apply(keyboard),
            Event::Answered { action, error } => self.answer(action, error),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Brightness(Monitor<Service<Displays>>);

impl Brightness {
    #[must_use]
    pub fn start() -> Brightness {
        Brightness(Monitor::start())
    }

    #[must_use]
    pub fn state(&self) -> State {
        self.0.state()
    }

    pub fn read<R>(&self, read: impl FnOnce(&State) -> R) -> R {
        self.0.read(read)
    }

    pub fn changes(&self) -> impl Stream<Item = State> + Send + 'static {
        self.0.changes()
    }

    #[must_use]
    pub fn unavailable(&self) -> Option<String> {
        self.0.unavailable()
    }

    pub fn set(&self, id: &str, level: f32) {
        let mut target = None;
        self.0.edit(|state| {
            let Some(display) = state.displays.iter_mut().find(|display| display.id == id) else {
                return false;
            };
            let level = level.clamp(display.control.lowest(), 1.0);
            target = Some(level);
            display.level.apply(level)
        });
        if let Some(level) = target {
            self.0.attempt(Request::Set {
                id: id.to_owned(),
                level,
            });
        }
    }

    pub fn set_keyboard(&self, level: u32) {
        let mut target = None;
        self.0.edit(|state| {
            let Some(keyboard) = &mut state.keyboard else {
                return false;
            };
            let moved = keyboard.at(level);
            target = Some(moved.level);
            keyboard.apply(moved)
        });
        if let Some(level) = target {
            self.0.attempt(Request::Keyboard(level));
        }
    }

    pub fn toggle_keyboard(&self) {
        if let Some(keyboard) = self.0.read(|state| state.keyboard) {
            self.set_keyboard(keyboard.toggled());
        }
    }
}
