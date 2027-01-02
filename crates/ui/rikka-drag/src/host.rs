use rikka_renderer::Renderer;
use rikka_sync::MutexGuard;
use rikka_ui::{Event, Ui};
use rikka_wayland::{Host, Scale};
use rikka_wayland_client::wl_surface::WlSurface;

/// The surface a drag starts from and the scale it is drawn at.
#[derive(Clone, Debug)]
pub struct Origin {
    pub surface: WlSurface,
    pub scale: Scale,
}

/// The surfaces of a program that drags may start from and land on.
pub trait DragHost {
    type Key: Copy + Eq;

    fn wayland(&self) -> &Host;

    fn drawing_on(&self, surface: &WlSurface) -> Option<Self::Key>;

    fn origin(&self, key: Self::Key) -> Option<Origin>;

    fn ui(&mut self, key: Self::Key) -> Option<&mut Ui>;

    fn renderer(&mut self) -> Option<MutexGuard<'_, Renderer>>;

    /// Carries out what the interface asked for while it handled an event.
    fn settle(&mut self, _key: Self::Key) {}

    fn dispatch_event(&mut self, key: Self::Key, event: Event) {
        if let Some(ui) = self.ui(key) {
            ui.handle_event(event);
        }
        self.settle(key);
    }
}
