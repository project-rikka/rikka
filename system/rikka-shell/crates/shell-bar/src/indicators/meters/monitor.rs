use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use futures_util::Stream;
use rikka_sysmon::Vitals;
use rikka_worker::Observable;
use shell_feeds::vitals::History;

#[derive(Clone, Default)]
pub(crate) struct Monitor(Rc<Inner>);

#[derive(Default)]
struct Inner {
    history: RefCell<History>,
    changed: Observable<()>,
}

impl Monitor {
    pub(crate) fn record(&self, vitals: Arc<Vitals>) {
        if self.0.history.borrow_mut().record(vitals) {
            self.0.changed.set(());
        }
    }

    pub(crate) fn read<T>(&self, read: impl FnOnce(&History) -> T) -> T {
        read(&self.0.history.borrow())
    }

    pub(crate) fn changes(&self) -> impl Stream<Item = ()> + Send + 'static {
        self.0.changed.changes()
    }
}

impl std::fmt::Debug for Monitor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Monitor")
            .field("measured", &self.0.history.borrow().vitals().is_some())
            .finish()
    }
}
