use crate::create::{self, Limits};
use crate::geometry::{Point, Rect};
use crate::keystrokes::KeyInput;
use crate::messages::{Input, Tracked, WM_MOUSEMOVE, WM_NCHITTEST, send, send_structure};
use crate::metrics::Dots;
use crate::mouse::packed;
use crate::position::{self, NO_ACTIVATE, NO_ORDER, WindowPosition};
use crate::session::Session;
use crate::threads;
use crate::windows::{STYLE_MAXIMIZED, STYLE_MINIMIZED, STYLE_VISIBLE, Window};

const WM_KEYDOWN: u32 = 0x0100;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_SIZING: u32 = 0x0214;
pub(crate) const WM_MOVING: u32 = 0x0216;
pub(crate) const WM_ENTERSIZEMOVE: u32 = 0x0231;
pub(crate) const WM_EXITSIZEMOVE: u32 = 0x0232;
const KEY_ESCAPE: u8 = 0x1b;

const MINIMIZED_WIDTH: i32 = 160;
const MINIMIZED_HEIGHT: i32 = 28;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Edge(u32);

impl Edge {
    pub(crate) const NONE: Self = Self(0);
    const LEFT: [u32; 3] = [1, 4, 7];
    const RIGHT: [u32; 3] = [2, 5, 8];
    const TOP: [u32; 3] = [3, 4, 5];
    const BOTTOM: [u32; 3] = [6, 7, 8];

    pub(crate) fn from_command(command: u64) -> Self {
        Self((command & 0xf) as u32)
    }

    fn moved(self, rect: Rect, by: Point, limits: &Limits) -> Rect {
        if self == Self::NONE {
            return rect.offset(by);
        }
        let [.., least_width, least_height, most_width, most_height] = *limits;
        let width = |wanted: i32| wanted.clamp(least_width, most_width.max(least_width));
        let height = |wanted: i32| wanted.clamp(least_height, most_height.max(least_height));
        let mut rect = rect;
        if Self::LEFT.contains(&self.0) {
            rect.left = rect.right - width(rect.width() - by.x);
        }
        if Self::RIGHT.contains(&self.0) {
            rect.right = rect.left + width(rect.width() + by.x);
        }
        if Self::TOP.contains(&self.0) {
            rect.top = rect.bottom - height(rect.height() - by.y);
        }
        if Self::BOTTOM.contains(&self.0) {
            rect.bottom = rect.top + height(rect.height() + by.y);
        }
        rect
    }
}

fn with_parent(session: &Session, handle: u32) -> Option<(Window, Rect)> {
    let windows = session.windows.lock();
    let window = windows.get(handle)?.clone();
    let parent = windows.get(window.parent)?.client;
    Some((window, parent))
}

fn place(session: &Session, handle: u32, rect: Rect, parent: Rect) {
    let wanted = WindowPosition {
        x: rect.left - parent.left,
        y: rect.top - parent.top,
        width: rect.width(),
        height: rect.height(),
        flags: NO_ORDER | NO_ACTIVATE,
        ..WindowPosition::default()
    };
    position::set(session, handle, wanted, None);
}

fn follow(session: &Session, mut followed: impl FnMut(Point)) -> Option<Point> {
    let thread = threads::current(session).ok()?;
    loop {
        let (number, point) = match thread.queue.wait_while_tracking(session) {
            Ok(Tracked::Input(Input::Mouse(mouse))) => (mouse.number, mouse.point),
            Ok(Tracked::Input(Input::Contact(told))) => match told.as_mouse() {
                Some(told) => told,
                None => continue,
            },
            Ok(Tracked::Input(Input::Key(KeyInput {
                number: WM_KEYDOWN,
                key: KEY_ESCAPE,
                ..
            })))
            | Ok(Tracked::Quit)
            | Err(_) => return None,
            Ok(_) => continue,
        };
        match number {
            WM_LBUTTONUP => return Some(point),
            WM_MOUSEMOVE => followed(point),
            _ => {}
        }
    }
}

pub(crate) fn drag(session: &Session, handle: u32, edge: Edge, start: Point) {
    let Some((window, parent)) = with_parent(session, handle) else {
        return;
    };
    if window.style & STYLE_MAXIMIZED != 0 {
        return;
    }
    let limits = create::size_limits(session, handle);
    let message = if edge == Edge::NONE {
        WM_MOVING
    } else {
        WM_SIZING
    };
    send(session, handle, WM_ENTERSIZEMOVE, 0, 0);
    let end = follow(session, |point| {
        let inside = Point {
            x: point.x.clamp(parent.left, parent.right),
            y: point.y.clamp(parent.top, parent.bottom),
        };
        let by = Point {
            x: inside.x - start.x,
            y: inside.y - start.y,
        };
        let rect = edge.moved(window.rect, by, &limits);
        let (_, rect) = send_structure(session, handle, message, edge.0.into(), rect);
        place(session, handle, rect, parent);
    });
    if end.is_none() {
        place(session, handle, window.rect, parent);
    }
    send(session, handle, WM_EXITSIZEMOVE, 0, 0);
}

pub(crate) fn is_clicked(session: &Session, handle: u32, hit: u32) -> bool {
    follow(session, |_| {}).is_some_and(|point| {
        send(session, handle, WM_NCHITTEST, 0, packed(point)) == u64::from(hit)
    })
}

const MINIMIZED: u32 = STYLE_MINIMIZED | STYLE_VISIBLE;

fn minimized_places(area: Rect, dots: Dots) -> impl Iterator<Item = Rect> {
    let (width, height) = (dots.scale(MINIMIZED_WIDTH), dots.scale(MINIMIZED_HEIGHT));
    let columns = (area.width() / width).max(1);
    (0..).map(move |index| {
        Rect::from_size(
            area.left + index % columns * width,
            area.bottom - (index / columns + 1) * height,
            width,
            height,
        )
    })
}

pub(crate) fn minimized_place(session: &Session, window: &Window) -> Rect {
    let windows = session.windows.lock();
    let Some(parent) = windows.get(window.parent) else {
        return window.rect;
    };
    let taken: Vec<Rect> = { parent.children.iter() }
        .filter(|child| **child != window.handle)
        .filter_map(|child| windows.get(*child))
        .filter(|child| child.style & MINIMIZED == MINIMIZED)
        .map(|child| child.rect)
        .collect();
    minimized_places(parent.client, window.dots)
        .find(|place| taken.iter().all(|rect| rect.intersection(place).is_empty()))
        .unwrap_or(window.rect)
}

pub(crate) fn arrange_minimized(session: &Session, handle: u32) -> u32 {
    let (area, dots, minimized) = {
        let windows = session.windows.lock();
        let Some(parent) = windows.get(handle) else {
            return 0;
        };
        let minimized: Vec<u32> = { parent.children.iter().copied() }
            .filter(|child| {
                let child = windows.get(*child);
                child.is_some_and(|child| child.style & MINIMIZED == MINIMIZED)
            })
            .collect();
        (parent.client, parent.dots, minimized)
    };
    let row = if minimized.is_empty() {
        0
    } else {
        dots.scale(MINIMIZED_HEIGHT) as u32
    };
    for (child, rect) in minimized.into_iter().zip(minimized_places(area, dots)) {
        place(session, child, rect, area);
    }
    row
}
