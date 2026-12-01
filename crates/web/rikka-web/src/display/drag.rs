use std::fs::File;
use std::io::Write;
use std::os::fd::{AsFd, OwnedFd};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use rikka_clipboard::Offer;
use rikka_gecko_protocol::display::{self, DRAG_MARKER, DragActions, EmbedderMessage};
use rikka_picture::Feed;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::Errno;
use rustix::pipe::{PipeFlags, pipe_with};

use crate::display::hub::Hub;
use crate::display::surface::read_image;
use crate::display::view::{DragIcon, OutgoingDrag, ViewShared};

const GATHER_PATIENCE: Duration = Duration::from_secs(3);
const GATHER_LIMIT: usize = 64 * 1024 * 1024;
const CHUNK: usize = 64 * 1024;

pub(crate) fn outgoing(
    shared: &Arc<ViewShared>,
    serial: u32,
    mimes: Vec<String>,
    actions: DragActions,
    icon: Option<display::DragIcon>,
) {
    let hub = Arc::clone(shared.hub());
    hub.drags().outgoing = Some(serial);
    let icon = icon.and_then(|icon| {
        let image = icon.image;
        match read_image(icon.pixels.as_fd(), image.width, image.height) {
            Ok(rgba) => {
                let feed = Feed::new();
                feed.show(image.width, image.height, rgba);
                Some(DragIcon { feed, image })
            }
            Err(error) => {
                tracing::debug!(%error, "failed to read the engine's drag icon");
                None
            }
        }
    });
    shared.change(|state| {
        state.drag = Some(OutgoingDrag {
            serial,
            actions,
            offer: None,
            icon,
            entered: false,
        });
        true
    });
    let weak = Arc::downgrade(shared);
    let spawned = std::thread::Builder::new()
        .name("rikka-web-drag".into())
        .spawn(move || gather(&hub, &weak, serial, mimes));
    if let Err(error) = spawned {
        tracing::warn!(%error, "failed to read the engine's drag data");
    }
}

pub(crate) fn serve_drop(hub: &Hub, serial: u32, mime: String, fd: OwnedFd) {
    let Some(offer) = hub
        .drags()
        .incoming
        .as_ref()
        .filter(|(incoming, _)| *incoming == serial)
        .map(|(_, offer)| offer.clone())
    else {
        return;
    };
    let spawned = std::thread::Builder::new()
        .name("rikka-web-drop".into())
        .spawn(move || {
            let Some(data) = offer.read(&mime) else {
                return;
            };
            if let Err(error) = File::from(fd).write_all(&data) {
                tracing::debug!(%error, "engine closed the drop pipe");
            }
        });
    if let Err(error) = spawned {
        tracing::warn!(%error, "failed to serve dropped data");
    }
}

fn gather(hub: &Hub, shared: &Weak<ViewShared>, serial: u32, mimes: Vec<String>) {
    let deadline = Instant::now() + GATHER_PATIENCE;
    let mut offer = Offer::new().with(DRAG_MARKER, hub.marker(serial));
    let mut gathered = 0;
    for mime in mimes {
        let (reading, writing) = match pipe_with(PipeFlags::CLOEXEC) {
            Ok(pipe) => pipe,
            Err(error) => {
                tracing::warn!(%error, "failed to open a drag pipe");
                return;
            }
        };
        hub.send(EmbedderMessage::DragSend {
            serial,
            mime: mime.clone(),
            fd: writing,
        });
        match read_until(&reading, deadline, GATHER_LIMIT - gathered) {
            Some(data) => {
                gathered += data.len();
                offer = offer.with(mime, data);
            }
            None => break,
        }
    }
    let Some(shared) = shared.upgrade() else {
        return;
    };
    shared.change(|state| {
        let Some(drag) = state.drag.as_mut().filter(|drag| drag.serial == serial) else {
            return false;
        };
        drag.offer = Some(offer);
        true
    });
}

fn read_until(reading: &OwnedFd, deadline: Instant, limit: usize) -> Option<Vec<u8>> {
    let mut data = Vec::new();
    let mut chunk = vec![0; CHUNK];
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            tracing::debug!("engine drag data took too long");
            return None;
        }
        let timeout = Timespec::try_from(remaining).ok()?;
        let mut fds = [PollFd::new(reading, PollFlags::IN)];
        match poll(&mut fds, Some(&timeout)) {
            Ok(0) => continue,
            Ok(_) => {}
            Err(Errno::INTR) => continue,
            Err(error) => {
                tracing::debug!(%error, "failed to wait for engine drag data");
                return None;
            }
        }
        match rustix::io::read(reading, &mut chunk) {
            Ok(0) => return Some(data),
            Ok(read) => {
                if data.len() + read > limit {
                    tracing::debug!("engine drag data exceeds the limit");
                    return None;
                }
                data.extend_from_slice(&chunk[..read]);
            }
            Err(Errno::INTR | Errno::AGAIN) => {}
            Err(error) => {
                tracing::debug!(%error, "failed to read engine drag data");
                return None;
            }
        }
    }
}
