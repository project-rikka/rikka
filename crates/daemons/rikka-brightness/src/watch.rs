use std::os::fd::AsFd;

use rikka_worker::{EventNotifier, Stop, Worker, event_fd};

const THREAD: &str = "rikka-brightness-udev";
const BACKLIGHT: &str = "backlight";
const DRM: &str = "drm";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Uevent {
    Backlight,
    Connectors,
}

pub(crate) struct Stopper(EventNotifier);

impl Stop for Stopper {
    fn stop(&self) {
        if let Err(error) = self.0.notify() {
            tracing::debug!(%error, "failed to stop the udev watch");
        }
    }
}

pub(crate) type Udev = Worker<Stopper>;

pub(crate) fn watch(deliver: impl Fn(Uevent) -> bool + Send + 'static) -> std::io::Result<Udev> {
    let (notifier, stopped) = event_fd()?;
    Worker::spawn(THREAD, Stopper(notifier), move || {
        let socket = udev::MonitorBuilder::new()?
            .match_subsystem(BACKLIGHT)?
            .match_subsystem(DRM)?
            .listen()?;
        Ok::<_, std::io::Error>(move || {
            loop {
                match stopped.wait_readable(socket.as_fd(), None) {
                    Ok(true) => {}
                    Ok(false) => return,
                    Err(error) => {
                        tracing::warn!(%error, "udev watch failed");
                        return;
                    }
                }
                let mut heard = Vec::new();
                for event in socket.iter() {
                    let uevent = match event.subsystem().and_then(|name| name.to_str()) {
                        Some(BACKLIGHT) => Uevent::Backlight,
                        Some(DRM) => Uevent::Connectors,
                        _ => continue,
                    };
                    if !heard.contains(&uevent) {
                        heard.push(uevent);
                    }
                }
                if !heard.into_iter().all(&deliver) {
                    return;
                }
            }
        })
    })
    .map_err(|error| match error {
        rikka_worker::Error::Spawn(error) | rikka_worker::Error::Startup(error) => error,
        rikka_worker::Error::Exited => std::io::Error::other("udev watch exited during startup"),
    })
}
