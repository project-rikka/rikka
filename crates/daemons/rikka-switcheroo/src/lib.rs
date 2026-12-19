mod gpu;
mod session;

use futures_util::Stream;
use rikka_bus::{Monitor, Service};

pub use gpu::{Gpu, GpuPreference, State};

use crate::session::Daemon;

#[derive(Clone, Debug)]
pub struct Switcheroo(Monitor<Service<Daemon>>);

impl Switcheroo {
    #[must_use]
    pub fn start() -> Switcheroo {
        Switcheroo(Monitor::start())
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
}
