use rikka_drag::{DragHost, Origin};
use rikka_present::Presenter;
use rikka_renderer::Renderer;
use rikka_sync::MutexGuard;
use rikka_ui::{Ui, WindowRef};
use rikka_ui_host::Embedder;
use rikka_wayland::Host;
use rikka_wayland_client::wl_surface::WlSurface;

use crate::tasks::WindowId;
use crate::wayland::client::Client;
use crate::wayland::session::Session;
use crate::wayland::window_state::WindowState;

pub(crate) type Hosting = Embedder<WindowId, WindowState, Presenter>;

pub(crate) fn window_of(hosting: &Hosting, surface: &WlSurface) -> Option<WindowId> {
    hosting
        .iter()
        .find(|(_, hosted)| hosted.state.toplevel.surface() == surface)
        .map(|(id, _)| *id)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reached {
    Window,
    Border,
}

pub(crate) fn reached_by(hosting: &Hosting, surface: &WlSurface) -> Option<(WindowId, Reached)> {
    hosting.iter().find_map(|(id, hosted)| {
        let toplevel = &hosted.state.toplevel;
        match () {
            _ if toplevel.surface() == surface => Some((*id, Reached::Window)),
            _ if toplevel.is_bordered_by(surface) => Some((*id, Reached::Border)),
            _ => None,
        }
    })
}

pub(crate) struct Windows<'a> {
    pub(crate) hosting: &'a mut Hosting,
    pub(crate) session: &'a Session,
    pub(crate) client: &'a Client,
    closing: &'a mut Vec<WindowId>,
}

impl<'a> Windows<'a> {
    pub(crate) fn new(
        hosting: &'a mut Hosting,
        session: &'a Session,
        client: &'a Client,
        closing: &'a mut Vec<WindowId>,
    ) -> Self {
        Self {
            hosting,
            session,
            client,
            closing,
        }
    }

    pub(crate) fn closes(&self, id: WindowId) -> bool {
        self.closing.contains(&id)
    }

    pub(crate) fn close(&mut self, id: WindowId) {
        if !self.closing.contains(&id) {
            self.closing.push(id);
        }
    }

    pub(crate) fn withhold(&mut self, id: WindowId, withheld: bool) {
        let Some(hosted) = self.hosting.get_mut(&id) else {
            return;
        };
        hosted.state.withhold(withheld);
        let drawable = hosted.state.is_drawable();
        if drawable && !hosted.is_drawable() {
            hosted.frame_answered();
        }
        hosted.drawable(drawable);
        if drawable {
            hosted.ui.request_redraw();
        }
    }

    pub(crate) fn service(&mut self, id: WindowId) {
        let Some(hosted) = self.hosting.get_mut(&id) else {
            return;
        };
        let closes = hosted
            .state
            .service(&mut hosted.ui, self.session, self.client);
        let raising = hosted.state.take_raising();
        let quits = hosted.state.take_quitting();
        let hides = hosted.state.take_hiding();
        if closes {
            self.close(id);
        } else if hides {
            self.hide(id);
        }
        self.raise(id, raising);
        if quits {
            self.quit();
        }
    }

    pub(crate) fn service_all(&mut self) {
        let mut raising = Vec::new();
        let mut quits = false;
        let mut closing = Vec::new();
        let mut hiding = Vec::new();
        for (id, hosted) in self.hosting.iter_mut() {
            if hosted
                .state
                .service(&mut hosted.ui, self.session, self.client)
            {
                closing.push(*id);
            } else if hosted.state.take_hiding() {
                hiding.push(*id);
            }
            raising.push((*id, hosted.state.take_raising()));
            quits |= hosted.state.take_quitting();
        }
        for id in closing {
            self.close(id);
        }
        for id in hiding {
            self.hide(id);
        }
        for (id, targets) in raising {
            self.raise(id, targets);
        }
        if quits {
            self.quit();
        }
    }

    fn quit(&mut self) {
        let mut closing = Vec::new();
        for (id, hosted) in self.hosting.iter_mut() {
            if self.closing.contains(id) {
                continue;
            }
            let closes = hosted.state.closing.ask(&mut hosted.ui)
                || hosted
                    .state
                    .service(&mut hosted.ui, self.session, self.client);
            if closes {
                closing.push(*id);
            }
        }
        for id in closing {
            self.close(id);
        }
    }

    fn hide(&mut self, id: WindowId) {
        self.hosting.release_surface(&id);
        let Some(hosted) = self.hosting.get_mut(&id) else {
            return;
        };
        if let Some(blurred) = hosted.state.hide(&mut hosted.ui, self.client) {
            hosted.ui.start(blurred);
        }
    }

    fn raise(&mut self, from: WindowId, targets: Vec<WindowRef>) {
        for target in targets {
            let target = WindowId::from(target.get());
            let Some(raised) = self.hosting.get_mut(&target) else {
                tracing::debug!("no window matches {target:?}");
                continue;
            };
            raised.state.reveal(self.session, None);
            let (Some(asking), Some(raised)) = (self.hosting.get(&from), self.hosting.get(&target))
            else {
                continue;
            };
            self.session.transfer_focus(
                asking.state.toplevel.surface(),
                raised.state.toplevel.surface(),
            );
        }
    }
}

impl DragHost for Windows<'_> {
    type Key = WindowId;

    fn wayland(&self) -> &Host {
        &self.client.host
    }

    fn drawing_on(&self, surface: &WlSurface) -> Option<WindowId> {
        window_of(self.hosting, surface)
    }

    fn origin(&self, id: WindowId) -> Option<Origin> {
        self.hosting.get(&id).map(|hosted| Origin {
            surface: hosted.state.toplevel.surface().clone(),
            scale: hosted.state.scale(),
        })
    }

    fn ui(&mut self, id: WindowId) -> Option<&mut Ui> {
        self.hosting.get_mut(&id).map(|hosted| &mut hosted.ui)
    }

    fn renderer(&mut self) -> Option<MutexGuard<'_, Renderer>> {
        self.hosting.renderer()
    }

    fn settle(&mut self, id: WindowId) {
        self.service(id);
    }
}
