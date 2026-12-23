//! Whose turn it is on a screen the agent shares with the person.

use std::sync::Arc;
use std::time::Duration;

use rikka_types::PointerButton;
use tokio::sync::watch;
use tokio::time::Instant;

/// How long the person's hands must rest before the agent goes on.
pub const REST: Duration = Duration::from_millis(1500);

const LONGEST_HOLD: Duration = Duration::from_secs(30);

/// What the person just did on the screen; moving the pointer alone is not worth telling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Touch {
    Pressed(PointerButton),
    Released(PointerButton),
    /// Every held button came up without a release of its own.
    LetGo,
    Used,
}

#[derive(Clone, Debug, Default)]
struct Person {
    holding: Vec<PointerButton>,
    last: Option<Instant>,
    untold: bool,
    agent: u32,
}

impl Person {
    fn rested_at(&self) -> Option<Instant> {
        let rest = match self.holding.is_empty() {
            true => REST,
            false => LONGEST_HOLD,
        };
        self.last.map(|last| last + rest)
    }
}

/// Lets the person go first: the agent waits while they use the screen and learns that they did.
#[derive(Clone, Debug)]
pub struct Turns(Arc<watch::Sender<Person>>);

/// Marks the agent as at work on the screen until it is dropped.
#[derive(Debug)]
pub struct AtWork(Turns);

impl Default for Turns {
    fn default() -> Turns {
        Turns(Arc::new(watch::channel(Person::default()).0))
    }
}

impl Turns {
    pub fn person(&self, touch: Touch) {
        self.0.send_modify(|person| {
            if person
                .last
                .is_some_and(|last| last.elapsed() >= LONGEST_HOLD)
            {
                person.holding.clear();
            }
            match touch {
                Touch::Pressed(button) if person.holding.contains(&button) => {}
                Touch::Pressed(button) => person.holding.push(button),
                Touch::Released(button) => person.holding.retain(|held| *held != button),
                Touch::LetGo => person.holding.clear(),
                Touch::Used => {}
            }
            person.last = Some(Instant::now());
            person.untold = true;
        });
    }

    /// Waits until the person's hands rest.
    pub async fn rested(&self) {
        let mut person = self.0.subscribe();
        loop {
            let rested = person.borrow_and_update().rested_at();
            let moved = person.changed();
            let Some(at) = rested.filter(|at| *at > Instant::now()) else {
                return;
            };
            tokio::select! {
                () = tokio::time::sleep_until(at) => {}
                _ = moved => {}
            }
        }
    }

    /// Whether the person used the screen since this was last asked.
    #[must_use]
    pub fn take_untold(&self) -> bool {
        self.0
            .send_if_modified(|person| std::mem::take(&mut person.untold))
    }

    #[must_use]
    pub fn at_work(&self) -> AtWork {
        self.0.send_modify(|person| person.agent += 1);
        AtWork(self.clone())
    }

    /// Whether the agent works the pointer now, so that the person's bare moves would disturb it.
    #[must_use]
    pub fn is_agents(&self) -> bool {
        let person = self.0.borrow();
        person.agent > 0 && person.holding.is_empty()
    }
}

impl Drop for AtWork {
    fn drop(&mut self) {
        self.0.0.send_modify(|person| person.agent -= 1);
    }
}
