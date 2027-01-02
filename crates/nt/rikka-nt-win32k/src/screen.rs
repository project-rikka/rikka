use rikka_nt_graphics::{ColorSpace, Covered, Frame, Layer, Light, Mode, Screen, ShownWindow};
use rikka_nt_kernel::subsystem::preferences;

use crate::display::{HEADLESS, PlacedLayer};
use crate::frame::shown_part;
use crate::geometry::Rect;
use crate::position;
use crate::session::Session;
use crate::tasks::Task;

#[derive(Debug)]
pub(crate) struct WindowScreen;

impl Screen for WindowScreen {
    fn modifiers(&self, format: u32) -> Vec<u64> {
        Session::current().map_or_else(|_| Vec::new(), |session| session.display.modifiers(format))
    }

    fn mode(&self) -> Mode {
        let screen = Session::current().map_or(HEADLESS, |session| session.display.screen());
        Mode {
            width: screen.width as u32,
            height: screen.height as u32,
            refresh: screen.refresh,
        }
    }

    fn takes(&self, space: ColorSpace) -> bool {
        let is_usual = space == ColorSpace::default();
        (is_usual || preferences().has_hdr)
            && Session::current().is_ok_and(|session| session.display.takes(space))
    }

    fn light(&self) -> Light {
        if !preferences().has_hdr {
            return Light::USUAL;
        }
        Session::current().map_or(Light::USUAL, |session| session.display.light())
    }

    fn size(&self, window: u64) -> Option<[u32; 2]> {
        let session = Session::current().ok()?;
        let windows = session.windows.lock();
        let client = windows.get(windows.resolve(window as u32)?)?.client;
        Some([client.width(), client.height()].map(|side| side.max(0) as u32))
    }

    fn cover(&self, window: u64, [left, top, right, bottom]: [i32; 4]) -> Option<Covered> {
        let session = Session::current().ok()?;
        let (shown, target, client) = {
            let windows = session.windows.lock();
            let target = windows.resolve(window as u32)?;
            let shown = windows.top_level(target);
            let corner = windows.get(shown)?.rect.origin().negated();
            (shown, target, windows.get(target)?.client.offset(corner))
        };
        let area = Rect::new(left, top, right, bottom);
        let part = session.display.present_over(shown, target, client, area);
        Some(Covered {
            size: [client.width(), client.height()].map(|side| side.max(0) as u32),
            part: part.map(|part| [part.left, part.top, part.right, part.bottom]),
        })
    }

    fn corner_radius(&self, window: u64) -> f32 {
        let radius = || {
            let session = Session::current().ok()?;
            let windows = session.windows.lock();
            let target = windows.resolve(window as u32)?;
            let top = windows.get(windows.top_level(target))?;
            let is_whole = windows.get(target)?.client == top.rect;
            let glass = top.composition.glass(top).filter(|_| is_whole)?;
            Some(glass.corners.radius as f32)
        };
        radius().unwrap_or_default()
    }

    fn shows_through(&self, window: u64) -> bool {
        let Ok(session) = Session::current() else {
            return false;
        };
        let windows = session.windows.lock();
        let top = windows
            .resolve(window as u32)
            .and_then(|target| windows.get(windows.top_level(target)));
        top.is_some_and(|top| top.composition.is_see_through(top))
    }

    fn window_of(&self, dc: u64) -> Option<u64> {
        let root = Session::current().ok()?.root();
        let window = crate::gdi::draw::window_of(dc as u32);
        (window != 0 && window != u64::from(root)).then_some(window)
    }

    fn show(&self, window: u64, frame: Frame) -> bool {
        let Ok(session) = Session::current() else {
            return false;
        };
        let Some(place) = place_of(session, window) else {
            return false;
        };
        let is_shown =
            session
                .display
                .show_picture(place.top, place.target, Some(place.area), frame);
        if session.display.note_pictures(place.top) {
            position::update_parts(session, place.target);
        }
        is_shown
    }

    fn arrange(&self, window: u64, layers: Vec<Layer>) -> bool {
        let Ok(session) = Session::current() else {
            return false;
        };
        let Some(place) = place_of(session, window) else {
            return false;
        };
        let corner = place.area.origin();
        let layers = layers
            .into_iter()
            .map(|layer| {
                let [left, top, right, bottom] = layer.area;
                PlacedLayer {
                    surface: layer.surface,
                    area: Rect::new(left, top, right, bottom).offset(corner),
                    source: layer.source,
                    opacity: layer.opacity,
                    is_above_children: layer.is_above_children,
                }
            })
            .collect();
        let is_shown = session
            .display
            .arrange_layers(place.top, place.target, layers);
        if session.display.note_pictures(place.top) {
            position::update_parts(session, place.target);
        }
        is_shown
    }

    fn show_below(&self, window: u64, area: Option<[i32; 4]>) {
        let Ok(session) = Session::current() else {
            return;
        };
        let changed = {
            let mut windows = session.windows.lock();
            let target = windows.resolve(window as u32);
            let client = target.and_then(|target| Some(windows.get(target)?.client.origin()));
            let (Some(target), Some(client)) = (target, client) else {
                return;
            };
            let top = windows.top_level(target);
            let Some(shown) = windows.get_mut(top) else {
                return;
            };
            let corner = shown.rect.origin();
            let area = area.map(|[left, top, right, bottom]| {
                Rect::new(left, top, right, bottom)
                    .offset(client)
                    .offset(corner.negated())
            });
            shown.composition.show_below(area).then_some(top)
        };
        if let Some(top) = changed {
            position::refresh_look(session, top);
        }
    }

    fn show_windows(&self, window: u64, shown: Vec<ShownWindow>) {
        let Ok(session) = Session::current() else {
            return;
        };
        let (host, changed) = {
            let mut windows = session.windows.lock();
            let Some(host) = windows.resolve(window as u32) else {
                return;
            };
            (host, windows.show_windows(host, &shown))
        };
        for guest in changed {
            let family = session.windows.lock().family(guest);
            for (window, thread) in family {
                if let Some(thread) = session.threads.get(thread) {
                    thread.queue.post_task(Task::PlaceVisuals(window));
                }
            }
            position::update_parts(session, guest);
        }
        position::update_parts(session, host);
    }

    fn place_visuals(&self, window: u64) {
        let Ok(session) = Session::current() else {
            return;
        };
        let (target, thread) = {
            let windows = session.windows.lock();
            let target = windows.resolve(window as u32);
            let Some(target) = target.and_then(|target| windows.get(target)) else {
                return;
            };
            (target.handle, target.thread)
        };
        if let Some(thread) = session.threads.get(thread) {
            thread.queue.post_task(Task::PlaceVisuals(target));
        }
    }

    fn show_layer(&self, window: u64, surface: u32, frame: Frame) -> bool {
        let Ok(session) = Session::current() else {
            return false;
        };
        place_of(session, window).is_some_and(|place| {
            session
                .display
                .show_picture(place.top, surface, None, frame)
        })
    }
}

struct WindowPlace {
    top: u32,
    target: u32,
    area: Rect,
}

fn place_of(session: &Session, window: u64) -> Option<WindowPlace> {
    let windows = session.windows.lock();
    let target = windows.resolve(window as u32)?;
    if !windows.is_visible(target) {
        return None;
    }
    let (top, shift) = windows.shown_top(target);
    let (shown, top_window) = (windows.get(target)?, windows.get(top)?);
    let part = shown_part(top_window);
    let corner = top_window.rect.origin().negated();
    Some(WindowPlace {
        top,
        target,
        area: { shown.client.offset(shift).offset(corner) }.offset(part.origin().negated()),
    })
}
