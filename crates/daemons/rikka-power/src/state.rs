use futures_util::Stream;

use crate::action::{Action, PowerCapabilities};
use crate::event::Event;
use crate::holders::Holder;
use crate::logind::Logind;
use crate::request::Request;
use rikka_bus::{Apply, Monitor, Refused, Refusing, Service};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub capabilities: PowerCapabilities,
    pub holders: Vec<Holder>,
    pub error: Option<Refused<Action>>,
}

impl State {
    pub fn idle_holders(&self) -> impl Iterator<Item = &Holder> {
        self.holders.iter().filter(|holder| holder.idle)
    }

    #[must_use]
    pub fn idle_held(&self) -> bool {
        self.idle_holders().next().is_some()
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
            Event::Started(capabilities) => self.capabilities.apply(capabilities),
            Event::Answered { action, error } => self.answer(action, error),
            Event::Held(holders) => {
                let moved = self.holders != holders;
                self.holders = holders;
                moved
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct Power(Monitor<Service<Logind>>);

impl Power {
    #[must_use]
    pub fn start() -> Power {
        Power(Monitor::start())
    }

    #[must_use]
    pub fn state(&self) -> State {
        self.0.state()
    }

    pub fn changes(&self) -> impl Stream<Item = State> + Send + 'static {
        self.0.changes()
    }

    pub fn ask(&self, action: Action) {
        self.0.attempt(Request::Ask(action));
    }

    pub fn suspend_unheld(&self) {
        self.0.attempt(Request::SuspendUnheld);
    }
}
