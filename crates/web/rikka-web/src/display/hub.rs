use std::os::fd::OwnedFd;
use std::sync::{Arc, Weak};

use rikka_engine_protocol::Packet;
use rikka_engine_protocol::messages::{ConfigureView, FocusView, Rect, ToEngine, to_engine};
use rikka_picture::Tick;
use rikka_sync::Mutex;
use rikka_types::Size;
use rikka_worker::CommandSender;

use crate::display::view::{Desired, ViewId, ViewShared, replace};

pub(crate) enum Command {
    Send(Packet<ToEngine>),
    Adopt(ViewId, Weak<ViewShared>),
    Released {
        view: ViewId,
        generation: u64,
        frame: u32,
    },
    Presented(ViewId, Tick),
    Hidden(ViewId),
    Stop,
}

pub(crate) struct Hub {
    commands: CommandSender<Command>,
    screen: Mutex<Option<(Size, f32)>>,
}

impl Hub {
    pub(crate) fn new(commands: CommandSender<Command>) -> Hub {
        Hub {
            commands,
            screen: Mutex::new(None),
        }
    }

    pub(crate) fn adopt_screen(&self, window: Size, scale: f32) -> bool {
        replace(&mut *self.screen.lock(), Some((window, scale)))
    }

    pub(crate) fn command(&self, command: Command) {
        if let Err(error) = self.commands.send(command) {
            tracing::debug!(%error, "engine connection stopped");
        }
    }

    pub(crate) fn send(&self, message: to_engine::Message) {
        self.send_with(message, []);
    }

    pub(crate) fn send_with(
        &self,
        message: to_engine::Message,
        descriptors: impl IntoIterator<Item = OwnedFd>,
    ) {
        let message = ToEngine {
            message: Some(message),
        };
        self.command(Command::Send(
            Packet::new(message).with_descriptors(descriptors),
        ));
    }

    pub(crate) fn adopt(&self, view: ViewId, shared: &Arc<ViewShared>) {
        self.command(Command::Adopt(view, Arc::downgrade(shared)));
    }

    pub(crate) fn configure(&self, view: ViewId, before: Option<Desired>, after: Desired) {
        let placed = |desired: Desired| Desired {
            focused: false,
            ..desired
        };
        if before.is_none_or(|before| placed(before) != placed(after)) {
            self.send(to_engine::Message::ConfigureView(ConfigureView {
                view,
                bounds: Some(Rect {
                    x: after.x,
                    y: after.y,
                    width: after.width,
                    height: after.height,
                }),
                scale: after.scale * after.reduction,
                visible: after.visible,
                fullscreen: after.fullscreen,
            }));
            if !after.visible {
                self.command(Command::Hidden(view));
            }
        }
        if before.is_none_or(|before| before.focused != after.focused) {
            self.focus(view, after.focused);
        }
    }

    pub(crate) fn focus(&self, view: ViewId, focused: bool) {
        self.send(to_engine::Message::FocusView(FocusView { view, focused }));
    }
}
