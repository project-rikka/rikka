#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

use std::sync::Arc;

use rikka_sync::Mutex;

#[cfg(unix)]
use self::unix::Hold;
#[cfg(windows)]
use self::windows::Hold;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Wake {
    Display,
    System,
}

#[derive(Debug)]
enum State {
    Acquiring,
    Held { _hold: Hold },
    Refused,
    Released,
}

#[derive(Debug)]
pub(crate) struct WakeLock {
    state: Arc<Mutex<State>>,
}

impl WakeLock {
    pub(crate) fn acquire(wake: Wake, who: String, reason: String) -> WakeLock {
        let state = Arc::new(Mutex::new(State::Acquiring));
        let asking = Arc::clone(&state);
        let spawned = std::thread::Builder::new()
            .name("rikka-sdk-wake".to_owned())
            .spawn(move || {
                let taken = Hold::acquire(wake, &who, &reason)
                    .inspect_err(|error| tracing::warn!("failed to keep {wake:?} awake: {error}"));
                let mut state = asking.lock();
                if matches!(*state, State::Acquiring) {
                    *state = match taken {
                        Ok(hold) => State::Held { _hold: hold },
                        Err(_) => State::Refused,
                    };
                }
            });
        if let Err(error) = spawned {
            tracing::warn!("failed to keep {wake:?} awake: {error}");
            *state.lock() = State::Refused;
        }
        WakeLock { state }
    }

    pub(crate) fn stop(&self) {
        let held = std::mem::replace(&mut *self.state.lock(), State::Released);
        drop(held);
    }

    pub(crate) fn is_held(&self) -> bool {
        matches!(*self.state.lock(), State::Held { .. })
    }
}

impl Drop for WakeLock {
    fn drop(&mut self) {
        self.stop();
    }
}
