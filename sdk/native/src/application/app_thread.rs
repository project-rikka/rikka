use rikka_app::Dispatcher;
use rikka_sync::Mutex;

static DISPATCHER: Mutex<Option<Dispatcher>> = Mutex::new(None);

pub(super) fn attach() {
    *DISPATCHER.lock() = rikka_app::dispatcher();
}

pub(super) fn detach() {
    *DISPATCHER.lock() = None;
}

pub(crate) fn on_app_thread(work: impl FnOnce() + Send + 'static) -> bool {
    let Some(dispatcher) = DISPATCHER.lock().clone() else {
        return false;
    };
    dispatcher.send(work).is_ok()
}
