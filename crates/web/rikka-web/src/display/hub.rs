use rikka_sync::{Mutex, MutexGuard};
use std::sync::Weak;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use rikka_gecko_protocol::display::{EmbedderMessage, ViewId};
use rikka_gecko_protocol::surface::BufferId;
use rikka_picture::SharedGpu;
use rikka_ui::DragOffer;
use rikka_worker::CommandSender;

use crate::display::view::{Desired, ViewShared};

pub(crate) enum Command {
    Send(EmbedderMessage),
    Adopt(Weak<ViewShared>),
    Forget(ViewId),
    Released {
        view: ViewId,
        generation: u64,
        buffer: BufferId,
    },
    Gpu(Option<SharedGpu>),
    Stop,
}

static NEXT_TOKEN: AtomicU64 = AtomicU64::new(1);

#[derive(Default)]
pub(crate) struct Drags {
    pub(crate) incoming: Option<(u32, DragOffer)>,
    pub(crate) outgoing: Option<u32>,
}

impl Drags {
    pub(crate) fn finish(&mut self, serial: u32) {
        if self.outgoing == Some(serial) {
            self.outgoing = None;
        }
        if self
            .incoming
            .as_ref()
            .is_some_and(|(incoming, _)| *incoming == serial)
        {
            self.incoming = None;
        }
    }
}

pub(crate) struct Hub {
    commands: CommandSender<Command>,
    token: u64,
    next_view: AtomicU32,
    next_serial: AtomicU32,
    drags: Mutex<Drags>,
}

impl Hub {
    pub(crate) fn new(commands: CommandSender<Command>) -> Hub {
        Hub {
            commands,
            token: NEXT_TOKEN.fetch_add(1, Ordering::Relaxed),
            next_view: AtomicU32::new(1),
            next_serial: AtomicU32::new(1),
            drags: Mutex::new(Drags::default()),
        }
    }

    pub(crate) fn next_view(&self) -> ViewId {
        self.next_view.fetch_add(1, Ordering::Relaxed)
    }

    pub(crate) fn next_serial(&self) -> u32 {
        self.next_serial.fetch_add(1, Ordering::Relaxed)
    }

    pub(crate) fn marker(&self, serial: u32) -> Vec<u8> {
        [&self.token.to_le_bytes()[..], &serial.to_le_bytes()].concat()
    }

    pub(crate) fn drags(&self) -> MutexGuard<'_, Drags> {
        self.drags.lock()
    }

    pub(crate) fn command(&self, command: Command) {
        if let Err(error) = self.commands.send(command) {
            tracing::debug!(%error, "engine display stopped");
        }
    }

    pub(crate) fn send(&self, message: EmbedderMessage) {
        self.command(Command::Send(message));
    }

    pub(crate) fn forget(&self, view: ViewId) {
        self.command(Command::Forget(view));
    }

    pub(crate) fn send_changes(&self, view: ViewId, before: Option<Desired>, after: Desired) {
        let changed = |pick: fn(&Desired) -> (u32, u32, u64)| {
            before.is_none_or(|before| pick(&before) != pick(&after))
        };
        if changed(|desired| (desired.width, desired.height, desired.scale.to_bits())) {
            self.send(EmbedderMessage::Geometry {
                view,
                width: after.width,
                height: after.height,
                scale: after.scale,
            });
        }
        if before.is_none_or(|before| before.visible != after.visible) {
            self.send(EmbedderMessage::Visibility {
                view,
                visible: after.visible,
            });
        }
        if before.is_none_or(|before| before.focused != after.focused) {
            self.send(EmbedderMessage::Focus {
                view,
                focused: after.focused,
            });
        }
    }
}
