use std::sync::Arc;
use std::time::{Duration, Instant};

use async_io::Timer;
use futures_channel::mpsc::{self, Sender};
use futures_util::StreamExt as _;
use futures_util::future::{Either, select};
use rikka_boost::service::{MAX_HOLD, OBJECT, SERVICE};
use rikka_sync::Mutex;
use zbus::connection::Builder;
use zbus::interface;

use crate::clocks::Clocks;
use crate::error::{Error, Result};

struct Boost {
    wanted: Arc<Mutex<Option<Instant>>>,
    wake: Sender<()>,
}

#[interface(name = "os.rikka.Boost1")]
impl Boost {
    fn hold(&mut self, milliseconds: u32) {
        let duration = Duration::from_millis(milliseconds.into()).min(MAX_HOLD);
        if duration.is_zero() {
            return;
        }
        let at = Instant::now() + duration;
        {
            let mut wanted = self.wanted.lock();
            *wanted = Some(wanted.map_or(at, |wanted| wanted.max(at)));
        }
        if let Err(error) = self.wake.try_send(())
            && error.is_disconnected()
        {
            tracing::warn!("the clock loop stopped: {error}");
        }
    }
}

pub(crate) async fn run(mut clocks: Clocks) -> Result<()> {
    let wanted = Arc::new(Mutex::new(None));
    let (wake, mut woken) = mpsc::channel(0);
    let _connection = Builder::system()
        .name(SERVICE)
        .serve_at(
            OBJECT,
            Boost {
                wanted: Arc::clone(&wanted),
                wake,
            },
        )
        .build()
        .await
        .map_err(Error::Serve)?;

    let mut expires_at: Option<Instant> = None;
    loop {
        let expiry = match expires_at {
            Some(at) => Timer::at(at),
            None => Timer::never(),
        };
        match select(woken.next(), expiry).await {
            Either::Left((Some(()), _)) => {
                let Some(at) = wanted.lock().take() else {
                    continue;
                };
                if expires_at.is_none() {
                    clocks.raise();
                }
                expires_at = Some(expires_at.map_or(at, |current| current.max(at)));
            }
            Either::Left((None, _)) => break,
            Either::Right(_) => {
                clocks.lower();
                expires_at = None;
            }
        }
    }
    clocks.lower();
    Ok(())
}
