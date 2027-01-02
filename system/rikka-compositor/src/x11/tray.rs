use std::sync::Arc;

use rikka_bus::Picture;
use rikka_compositor_geometry::{Logical, Point};
use rikka_compositor_reactor::Reactor;
use rikka_compositor_xwm::{TrayButton, TrayPicture, XWindowId};
use rikka_tray::{Press, Pressed, PublishedItem, Publisher, Scroll};

use super::X11;
use crate::session::SessionKind;
use crate::state::Compositor;

const ITEM_NAME: &str = "xembed";

#[derive(Debug, Default)]
pub(crate) struct TrayItems {
    publisher: Option<Publisher>,
}

impl TrayItems {
    fn publisher(
        &mut self,
        reactor: &Reactor<Compositor>,
        session: &SessionKind,
    ) -> Option<&Publisher> {
        if self.publisher.is_none() {
            let bus = session.bus()?;
            let presses = reactor
                .mailbox(|compositor: &mut Compositor, pressed: Pressed| {
                    compositor.tray_icon_pressed(pressed);
                })
                .inspect_err(|error| tracing::warn!("cannot hear tray icon presses: {error}"))
                .ok()?;
            self.publisher = Publisher::start(bus, move |pressed| {
                let _ = presses.send(pressed);
            })
            .inspect_err(|error| tracing::warn!("cannot publish X11 tray icons: {error}"))
            .ok();
        }
        self.publisher.as_ref()
    }
}

impl X11 {
    pub(crate) fn show_tray_icon(
        &mut self,
        reactor: &Reactor<Compositor>,
        session: &SessionKind,
        icon: XWindowId,
        name: String,
        picture: TrayPicture,
    ) {
        let Some(publisher) = self.tray.publisher(reactor, session) else {
            return;
        };
        let name = match name.trim() {
            "" => ITEM_NAME.to_owned(),
            named => named.to_owned(),
        };
        publisher.show(
            u64::from(icon.raw()),
            PublishedItem {
                title: name.clone(),
                name,
                picture: Picture {
                    width: picture.width,
                    height: picture.height,
                    pixels: Arc::from(picture.pixels),
                },
            },
        );
    }

    pub(crate) fn remove_tray_icon(&mut self, icon: XWindowId) {
        if let Some(publisher) = &self.tray.publisher {
            publisher.remove(u64::from(icon.raw()));
        }
    }

    pub(crate) fn forget_tray_icons(&mut self) {
        self.tray.publisher = None;
    }

    fn press_tray_icon(&mut self, icon: XWindowId, button: TrayButton, at: Point<f64, Logical>) {
        let at = self.units.pixel(at);
        if let Some(Err(error)) = self.command(|xwm| xwm.press_tray_icon(icon, button, at)) {
            tracing::debug!("cannot press X11 tray icon {icon}: {error}");
        }
    }
}

impl Compositor {
    fn tray_icon_pressed(&mut self, pressed: Pressed) {
        let Ok(raw) = u32::try_from(pressed.key) else {
            return;
        };
        let Some(at) = self
            .seats
            .get(self.input.seat)
            .map(|seat| seat.pointer().location())
        else {
            return;
        };
        self.x11
            .press_tray_icon(XWindowId::new(raw), button(pressed.press), at);
    }
}

fn button(press: Press) -> TrayButton {
    match press {
        Press::Activate { .. } => TrayButton::Left,
        Press::Secondary { .. } => TrayButton::Middle,
        Press::ContextMenu { .. } => TrayButton::Right,
        Press::Scroll(Scroll::Vertical(delta)) if delta > 0 => TrayButton::ScrollDown,
        Press::Scroll(Scroll::Vertical(_)) => TrayButton::ScrollUp,
        Press::Scroll(Scroll::Horizontal(delta)) if delta > 0 => TrayButton::ScrollRight,
        Press::Scroll(Scroll::Horizontal(_)) => TrayButton::ScrollLeft,
    }
}
