use rikka_compositor_geometry::{Logical, Point, Rect, Size};
use rikka_compositor_shell::{
    DecorationMode, PopupParent, ToplevelConfigure, ToplevelEvent, ToplevelId, ToplevelStates,
    WmCapabilities,
};
use rikka_compositor_surface::SurfaceId;

use crate::embed::EmbeddedWindow;
use crate::host::Host;
use crate::host::composing::Root;

const FILLING: ToplevelStates = ToplevelStates::TILED_LEFT
    .union(ToplevelStates::TILED_RIGHT)
    .union(ToplevelStates::TILED_TOP)
    .union(ToplevelStates::TILED_BOTTOM);

#[derive(Debug)]
struct Window {
    id: u64,
    toplevel: ToplevelId,
    configurable: bool,
    mapped: bool,
    offered: Option<ToplevelConfigure>,
}

#[derive(Debug, Default)]
pub(super) struct Windows {
    list: Vec<Window>,
    next: u64,
}

impl Windows {
    fn get_mut(&mut self, toplevel: ToplevelId) -> Option<&mut Window> {
        self.list
            .iter_mut()
            .find(|window| window.toplevel == toplevel)
    }

    fn is_mapped(&self, toplevel: ToplevelId) -> bool {
        self.list
            .iter()
            .any(|window| window.toplevel == toplevel && window.mapped)
    }
}

impl Host {
    pub(super) fn toplevel_event(&mut self, toplevel: ToplevelId, event: ToplevelEvent) {
        match event {
            ToplevelEvent::Created => {
                self.windows.next += 1;
                self.windows.list.push(Window {
                    id: self.windows.next,
                    toplevel,
                    configurable: false,
                    mapped: false,
                    offered: None,
                });
                if let Some(state) = self.shell.toplevel(toplevel) {
                    let surface = state.surface();
                    self.surfaces
                        .set_preferred_scale(surface, self.fit.room().scale);
                }
            }
            ToplevelEvent::InitialCommit => self.alter(toplevel, |window| {
                window.configurable = true;
                window.offered = None;
            }),
            ToplevelEvent::Mapped => {
                self.alter(toplevel, |window| window.mapped = true);
                self.raise(toplevel);
            }
            ToplevelEvent::Unmapped => {
                self.alter(toplevel, |window| {
                    window.mapped = false;
                    window.configurable = false;
                });
                self.windows_changed();
            }
            ToplevelEvent::Destroyed => {
                self.windows
                    .list
                    .retain(|window| window.toplevel != toplevel);
                self.windows_changed();
            }
            ToplevelEvent::Title => self.announce_windows(),
            ToplevelEvent::Parent | ToplevelEvent::Modal => self.windows_changed(),
            ToplevelEvent::Maximize
            | ToplevelEvent::Unmaximize
            | ToplevelEvent::Fullscreen { .. }
            | ToplevelEvent::Unfullscreen
            | ToplevelEvent::Decoration => {
                self.alter(toplevel, |window| window.offered = None);
            }
            ToplevelEvent::Configured { .. } => self.stale = true,
            ToplevelEvent::AppId
            | ToplevelEvent::Icon
            | ToplevelEvent::Tag
            | ToplevelEvent::Description
            | ToplevelEvent::Move { .. }
            | ToplevelEvent::Resize { .. }
            | ToplevelEvent::WindowMenu { .. }
            | ToplevelEvent::Minimize
            | ToplevelEvent::DragAttached { .. }
            | ToplevelEvent::Buttons
            | ToplevelEvent::Position => {}
        }
    }

    fn alter(&mut self, toplevel: ToplevelId, change: impl FnOnce(&mut Window)) {
        if let Some(window) = self.windows.get_mut(toplevel) {
            change(window);
        }
    }

    pub(super) fn raise(&mut self, toplevel: ToplevelId) {
        let front = self.ancestor(toplevel);
        let family: Vec<ToplevelId> = self
            .windows
            .list
            .iter()
            .map(|window| window.toplevel)
            .filter(|window| self.ancestor(*window) == front)
            .collect();
        self.windows
            .list
            .sort_by_key(|window| family.contains(&window.toplevel));
        self.windows_changed();
    }

    pub(super) fn raise_surface(&mut self, surface: SurfaceId) {
        let root = self.surfaces.root(surface);
        let toplevel = self
            .shell
            .toplevels()
            .find(|(_, state)| state.surface() == root)
            .map(|(toplevel, _)| toplevel);
        if let Some(toplevel) = toplevel {
            self.raise(toplevel);
        }
    }

    pub(super) fn close_window(&mut self, id: u64) {
        if let Some(window) = self.windows.list.iter().find(|window| window.id == id) {
            self.shell.close_toplevel(window.toplevel);
        }
    }

    fn windows_changed(&mut self) {
        self.stale = true;
        self.announce_windows();
        self.refocus();
    }

    fn announce_windows(&self) {
        let windows = self
            .windows
            .list
            .iter()
            .filter(|window| window.mapped && self.parent(window.toplevel).is_none())
            .map(|window| EmbeddedWindow {
                id: window.id,
                title: self
                    .shell
                    .toplevel(window.toplevel)
                    .and_then(|state| state.title())
                    .unwrap_or_default()
                    .to_owned(),
            })
            .collect();
        self.shared.set_windows(windows);
    }

    fn parent(&self, toplevel: ToplevelId) -> Option<ToplevelId> {
        self.shell
            .toplevel(toplevel)?
            .parent()
            .filter(|parent| self.windows.is_mapped(*parent))
    }

    fn ancestor(&self, toplevel: ToplevelId) -> ToplevelId {
        let mut current = toplevel;
        while let Some(parent) = self.parent(current) {
            current = parent;
        }
        current
    }

    fn family(&self) -> Vec<ToplevelId> {
        let mapped = || {
            self.windows
                .list
                .iter()
                .filter(|window| window.mapped)
                .map(|window| window.toplevel)
        };
        let Some(front) = mapped().rfind(|toplevel| self.parent(*toplevel).is_none()) else {
            return Vec::new();
        };
        std::iter::once(front)
            .chain(
                mapped().filter(|toplevel| *toplevel != front && self.ancestor(*toplevel) == front),
            )
            .collect()
    }

    pub(super) fn front_surface(&self) -> Option<SurfaceId> {
        let front = self.family().pop()?;
        Some(self.shell.toplevel(front)?.surface())
    }

    fn is_blocked(&self, toplevel: ToplevelId, family: &[ToplevelId]) -> bool {
        family.iter().any(|other| {
            self.parent(*other) == Some(toplevel)
                && self
                    .shell
                    .toplevel(*other)
                    .is_some_and(|state| state.modal())
        })
    }

    pub(super) fn window_content(&self, toplevel: ToplevelId) -> Rect<i32, Logical> {
        let Some(parent) = self.parent(toplevel) else {
            return self.room();
        };
        let around = self.window_content(parent);
        let size = self.inner(toplevel).size;
        let centred = |start: i32, room: i32, length: i32| start + ((room - length) / 2).max(0);
        Rect::new(
            Point::new(
                centred(around.loc.x, around.size.w, size.w),
                centred(around.loc.y, around.size.h, size.h),
            ),
            size,
        )
    }

    fn inner(&self, toplevel: ToplevelId) -> Rect<i32, Logical> {
        let Some(state) = self.shell.toplevel(toplevel) else {
            return Rect::zero();
        };
        state.window_geometry().unwrap_or_else(|| {
            let size = self
                .surfaces
                .get(state.surface())
                .and_then(|surface| surface.size());
            Rect::from_size(size.unwrap_or_else(Size::zero))
        })
    }

    pub(super) fn shown_roots(&self) -> Vec<Root> {
        let family = self.family();
        let mut roots = Vec::new();
        for toplevel in &family {
            let Some(state) = self.shell.toplevel(*toplevel) else {
                continue;
            };
            let blocked = self.is_blocked(*toplevel, &family);
            roots.push(Root {
                surface: state.surface(),
                at: self.window_content(*toplevel).loc - self.inner(*toplevel).loc,
                blocked,
            });
            let popups = self.popups_of(PopupParent::Toplevel(*toplevel));
            roots.extend(popups.into_iter().map(|(surface, at)| Root {
                surface,
                at,
                blocked,
            }));
        }
        roots
    }

    pub(super) fn least_size(&self) -> Size<i32, Logical> {
        self.windows
            .list
            .iter()
            .filter(|window| window.configurable)
            .filter_map(|window| self.shell.toplevel(window.toplevel))
            .filter(|state| state.parent().is_none())
            .map(|state| state.min_size())
            .fold(Size::zero(), |least, size| {
                Size::new(least.w.max(size.w), least.h.max(size.h))
            })
    }

    pub(super) fn configure_windows(&mut self) {
        let size = self.size();
        let active = self.family().pop();
        for index in 0..self.windows.list.len() {
            let window = &self.windows.list[index];
            let toplevel = window.toplevel;
            if !window.configurable {
                continue;
            }
            let has_parent = self
                .shell
                .toplevel(toplevel)
                .is_some_and(|state| state.parent().is_some());
            let mut states = match has_parent {
                true => ToplevelStates::empty(),
                false => FILLING,
            };
            if !window.mapped || active == Some(toplevel) {
                states |= ToplevelStates::ACTIVATED;
            }
            let wanted = ToplevelConfigure {
                size: (!has_parent).then_some(size),
                states,
                bounds: Some(size),
                capabilities: Some(WmCapabilities::empty()),
                decoration: Some(DecorationMode::ClientSide),
            };
            let waiting = window.offered.is_some()
                && self
                    .shell
                    .toplevel(toplevel)
                    .is_none_or(|state| state.awaiting_ack());
            if waiting || window.offered == Some(wanted) {
                continue;
            }
            self.windows.list[index].offered = Some(wanted);
            self.shell.configure_toplevel(toplevel, wanted);
        }
    }
}
