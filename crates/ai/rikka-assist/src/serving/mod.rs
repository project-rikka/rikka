mod host;
mod seats;
mod tools;

use rikka_sync::{Mutex, MutexGuard};
use std::sync::{Arc, Weak};

use rikka_tool::Function;
use tokio::sync::{oneshot, watch};

use crate::catalog::unwindowed;
use crate::documents::{Documents, Reading};
use crate::error::{Error, Result};
use crate::offering::Offering;
use host::Host;
use seats::Seats;

static OFFERED: Mutex<Weak<Registration>> = Mutex::new(Weak::new());

#[derive(Debug)]
struct Registration {
    shared: Arc<Shared>,
    _host: Host,
}

#[derive(Debug)]
pub(crate) struct Shared {
    offering: Offering,
    seats: Mutex<Seats>,
    changes: watch::Sender<()>,
}

/// Whether another program started this one for its own use, so that it is not the app the
/// person opened.
#[must_use]
pub fn is_hosted() -> bool {
    #[cfg(unix)]
    {
        crate::hosting::is_hosted()
    }
    #[cfg(not(unix))]
    {
        false
    }
}

#[must_use = "a window is offered only while its seat is held"]
#[derive(Debug)]
pub struct ToolRegistration {
    id: u64,
    registration: Arc<Registration>,
}

impl ToolRegistration {
    pub fn register(
        offering: Offering,
        title: impl Into<String>,
        functions: Vec<Function>,
    ) -> Result<ToolRegistration> {
        for function in &functions {
            unwindowed(function)?;
        }
        let title = title.into();
        let mut offered = OFFERED.lock();
        if let Some(registration) = offered.upgrade() {
            drop(offered);
            registration.accepts(&offering)?;
            let id = registration
                .shared
                .reseat(|seats| seats.add(title, functions));
            return Ok(ToolRegistration { id, registration });
        }
        let mut seats = Seats::default();
        let id = seats.add(title, functions);
        let registration = Registration::start(offering, seats)?;
        *offered = Arc::downgrade(&registration);
        Ok(ToolRegistration { id, registration })
    }

    pub fn set_title(&self, title: impl Into<String>) {
        self.registration
            .shared
            .seats()
            .retitle(self.id, title.into());
    }

    /// Lets the app's host learn what the window has open: `ask` hands the window where to answer.
    pub fn with_documents<S>(
        self,
        ask: impl Fn(oneshot::Sender<Documents>) -> Result<(), S> + Send + Sync + 'static,
    ) -> ToolRegistration {
        self.registration
            .shared
            .seats()
            .read_documents(self.id, Reading::new(ask));
        self
    }

    pub fn mark_active(&self) {
        self.registration.shared.reseat(|seats| seats.used(self.id));
    }
}

impl Drop for ToolRegistration {
    fn drop(&mut self) {
        self.registration
            .shared
            .reseat(|seats| seats.remove(self.id));
    }
}

impl Registration {
    fn accepts(&self, offering: &Offering) -> Result<()> {
        let offered = self.shared.offering.kit();
        match offered == offering.kit() {
            true => Ok(()),
            false => Err(Error::Offered {
                offered: offered.to_owned(),
                requested: offering.kit().to_owned(),
            }),
        }
    }

    fn start(offering: Offering, seats: Seats) -> Result<Arc<Registration>> {
        let shared = Arc::new(Shared {
            offering,
            seats: Mutex::new(seats),
            changes: watch::channel(()).0,
        });
        Ok(Arc::new(Registration {
            _host: Host::start(Arc::clone(&shared))?,
            shared,
        }))
    }
}

impl Shared {
    pub(crate) fn offering(&self) -> &Offering {
        &self.offering
    }

    pub(crate) fn seats(&self) -> MutexGuard<'_, Seats> {
        self.seats.lock()
    }

    pub(crate) fn changes(&self) -> watch::Receiver<()> {
        self.changes.subscribe()
    }

    fn reseat<T>(&self, change: impl FnOnce(&mut Seats) -> T) -> T {
        let (changed, moved) = {
            let mut seats = self.seats();
            let before = seats.fronted();
            let changed = change(&mut seats);
            (changed, !seats.fronts(before.as_ref()))
        };
        if moved {
            self.changes.send_replace(());
        }
        changed
    }
}
