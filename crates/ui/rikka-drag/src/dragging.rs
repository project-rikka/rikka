use std::time::Instant;

use rikka_types::{DragAction, Point};
use rikka_ui::{Accept, DragEnd, DragIcon, DragOffer, DragStart, Event, Offer, clear_drag_payload};
use rikka_ui_host::carried;
use rikka_wayland::{Host, Scale};
use rikka_wayland_client::wl_surface::WlSurface;
use rikka_wayland_client::xdg_toplevel::XdgToplevel;

use crate::data_device::{self, Delivery, DragEvent, Drags, Icon, Step};
use crate::ghost::Ghost;
use crate::host::{DragHost, Origin};
use crate::wire::{self, Local, Wire};

/// The drag this program started and the one hovering over it, which may be the same.
pub struct Dragging<K> {
    drags: Option<Drags>,
    active: Option<ActiveDrag<K>>,
    hovering: Option<Hovering<K>>,
}

struct ActiveDrag<K> {
    origin: K,
    offer: Offer,
    announced: bool,
    ghost: Option<Ghost>,
    moves_windows: bool,
}

struct Hovering<K> {
    over: K,
    offer: DragOffer,
    position: Point,
    accepted: Option<Accept>,
}

impl<K> Default for Dragging<K> {
    fn default() -> Self {
        Dragging {
            drags: None,
            active: None,
            hovering: None,
        }
    }
}

impl<K: Copy + Eq> Dragging<K> {
    /// Listens for drags on the session of `host`, calling `sink` from another thread. Without a
    /// session that can drag, every drag ends as soon as it starts.
    #[must_use]
    pub fn open(host: &Host, sink: impl Fn(DragEvent) + Send + 'static) -> Self {
        let drags = Drags::on(host, sink)
            .inspect_err(|error| tracing::warn!("drag and drop unavailable: {error}"))
            .ok();
        Dragging {
            drags,
            ..Dragging::default()
        }
    }

    #[must_use]
    pub fn is_active(&self) -> bool {
        self.active.is_some()
    }

    #[must_use]
    pub fn is_hovering(&self) -> bool {
        self.hovering.is_some()
    }

    #[must_use]
    pub fn origin(&self) -> Option<K> {
        self.active.as_ref().map(|active| active.origin)
    }

    #[must_use]
    pub fn moves_windows(&self) -> bool {
        self.active
            .as_ref()
            .is_some_and(|active| active.moves_windows)
    }

    /// Whether the origin of the active drag has yet to hear how it ended.
    #[must_use]
    pub fn is_unannounced(&self) -> bool {
        self.active.as_ref().is_some_and(|active| !active.announced)
    }

    pub fn begin(&mut self, host: &mut impl DragHost<Key = K>, key: K, start: DragStart) {
        if self.active.is_none() && self.take_up(host, key, start) {
            return;
        }
        host.dispatch_event(key, Event::DragEnded(DragEnd::Aborted));
        clear_drag_payload();
    }

    pub fn handle_event(&mut self, host: &mut impl DragHost<Key = K>, event: DragEvent) {
        match event.0 {
            Step::Entered {
                surface,
                x,
                y,
                delivery,
            } => self.entered(host, &surface, logical_point(x, y), delivery),
            Step::Moved { x, y } => {
                if let Some(hovering) = self.hovering.as_mut() {
                    hovering.position = logical_point(x, y);
                    self.moved(host);
                }
            }
            Step::Left => self.left(host),
            Step::Dropped { action } => self.dropped(host, action.unwrap_or(DragAction::Copy)),
            Step::Ended(end) => self.ended(host, end),
        }
    }

    pub fn cancel(&self) {
        if self.active.is_some()
            && let Some(drags) = &self.drags
            && let Err(error) = drags.cancel()
        {
            tracing::debug!("failed to cancel drag: {error}");
        }
    }

    pub fn surface_gone(&mut self, key: K) {
        if self.origin() == Some(key) {
            self.cancel();
        }
        if self
            .hovering
            .as_ref()
            .is_some_and(|hovering| hovering.over == key)
        {
            self.hovering = None;
            self.answer(None);
        }
    }

    /// Lets the active drag carry `toplevel` under the pointer, held at `grip`.
    pub fn attach(&self, toplevel: &XdgToplevel, grip: Point) -> bool {
        let Some(drags) = &self.drags else {
            return false;
        };
        match drags.attach(toplevel, grip.x.round() as i32, grip.y.round() as i32) {
            Ok(()) => true,
            Err(error) => {
                tracing::warn!("failed to attach window to drag: {error}");
                false
            }
        }
    }

    pub fn hide_ghost(&mut self) {
        if let Some(ghost) = self
            .active
            .as_mut()
            .and_then(|active| active.ghost.as_mut())
        {
            ghost.hide();
        }
    }

    /// Draws the picture under the pointer if it changed, and says when to look again.
    pub fn paint_ghost(&mut self, host: &mut impl DragHost<Key = K>) -> Option<Instant> {
        carried::paint(self.active.as_mut()?.ghost.as_mut()?, move || {
            host.renderer()
        })
    }

    /// Lets go of everything drawn or bound; has to come before the renderer goes.
    pub fn release(&mut self) {
        *self = Dragging::default();
    }

    fn take_up(&mut self, host: &mut impl DragHost<Key = K>, key: K, start: DragStart) -> bool {
        let (Some(drags), Some(Origin { surface, scale })) = (&self.drags, host.origin(key)) else {
            return false;
        };
        let DragStart {
            offer,
            actions,
            icon,
            moves_windows,
            ..
        } = start;
        let request = data_device::Start {
            entries: offer.entries().to_vec(),
            actions,
            origin: surface,
            icon: Some(asked_for(&icon)),
            moves_windows,
        };
        let started = match drags.start(request) {
            Ok(started) => started,
            Err(error) => {
                tracing::warn!("failed to start drag: {error}");
                return false;
            }
        };
        self.active = Some(ActiveDrag {
            origin: key,
            offer,
            announced: false,
            ghost: ghost_of(host, started.icon, icon, scale),
            moves_windows: started.moves_windows,
        });
        true
    }

    fn entered(
        &mut self,
        host: &mut impl DragHost<Key = K>,
        surface: &WlSurface,
        position: Point,
        delivery: Delivery,
    ) {
        self.left(host);
        let Some(over) = host.drawing_on(surface) else {
            self.answer(None);
            return;
        };
        let offer = DragOffer::new(delivery.mimes().iter().cloned()).actions(delivery.actions());
        let offer = match self.active.as_ref() {
            Some(active) => offer.ours(true).delivered_by(Local {
                offer: active.offer.clone(),
                _wire: delivery,
            }),
            None => offer.delivered_by(Wire(delivery)),
        };
        self.hovering = Some(Hovering {
            over,
            offer,
            position,
            accepted: None,
        });
        self.moved(host);
    }

    fn moved(&mut self, host: &mut impl DragHost<Key = K>) {
        let Some(hovering) = self.hovering.as_mut() else {
            return;
        };
        let over = hovering.over;
        let Some(ui) = host.ui(over) else {
            return;
        };
        ui.handle_event(Event::DragMoved {
            position: hovering.position,
            offer: hovering.offer.clone(),
        });
        let accepted = ui.drag_accepts();
        if hovering.accepted.as_ref() != accepted {
            hovering.accepted = accepted.cloned();
            let accepted = hovering.accepted.clone();
            self.answer(accepted.as_ref());
        }
        host.settle(over);
    }

    fn left(&mut self, host: &mut impl DragHost<Key = K>) {
        if let Some(hovering) = self.hovering.take() {
            host.dispatch_event(hovering.over, Event::DragLeft);
        }
    }

    fn dropped(&mut self, host: &mut impl DragHost<Key = K>, action: DragAction) {
        let Some(hovering) = self.hovering.take() else {
            return;
        };
        if hovering.accepted.is_none() {
            host.dispatch_event(hovering.over, Event::DragLeft);
            return;
        }
        let origin = self.origin();
        if let Some(origin) = origin {
            host.dispatch_event(origin, Event::DragTaken);
        }
        host.dispatch_event(
            hovering.over,
            Event::DragDropped {
                position: hovering.position,
                offer: hovering.offer,
                action,
            },
        );
        if origin.is_some() {
            self.announce(host, DragEnd::Landed(action));
        }
    }

    fn ended(&mut self, host: &mut impl DragHost<Key = K>, end: DragEnd) {
        self.announce(host, end);
        self.active = None;
        self.left(host);
        if let Some(drags) = &self.drags
            && let Err(error) = drags.release_icon()
        {
            tracing::debug!("drag icon outlived drag: {error}");
        }
    }

    fn announce(&mut self, host: &mut impl DragHost<Key = K>, end: DragEnd) {
        let Some(active) = self.active.as_mut().filter(|active| !active.announced) else {
            return;
        };
        active.announced = true;
        host.dispatch_event(active.origin, Event::DragEnded(end));
        clear_drag_payload();
    }

    fn answer(&self, accept: Option<&Accept>) {
        if let Some(drags) = &self.drags
            && let Err(error) = drags.accept(accept.map(wire::answer))
        {
            tracing::debug!("drag request got no reply: {error}");
        }
    }
}

impl<K> std::fmt::Debug for Dragging<K> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Dragging")
            .field("active", &self.active.is_some())
            .field("hovering", &self.hovering.is_some())
            .finish_non_exhaustive()
    }
}

fn ghost_of(
    host: &mut impl DragHost,
    surface: Option<WlSurface>,
    icon: DragIcon,
    scale: Scale,
) -> Option<Ghost> {
    let surface = surface?;
    let wayland = host.wayland().clone();
    let mut renderer = host.renderer()?;
    Ghost::new(&mut renderer, &wayland, &surface, icon, scale)
        .inspect_err(|error| tracing::warn!("failed to create drag icon: {error}"))
        .ok()
}

fn asked_for(icon: &DragIcon) -> Icon {
    Icon {
        hotspot_x: icon.hotspot.x.round() as i32,
        hotspot_y: icon.hotspot.y.round() as i32,
    }
}

fn logical_point(x: f64, y: f64) -> Point {
    Point::new(x as f32, y as f32)
}
