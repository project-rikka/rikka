use std::time::Instant;

use rikka_app::prelude::*;
use rikka_ui::{Action, DRAG_SLOP, ScrollSource};

use crate::face::Face;
use crate::framing::Framing;

const PICTURE: &str = "lightbox-picture";
const UNVEIL: &str = "lightbox-unveil";
const ARRIVING_SHIFT: &str = "lightbox-arriving-shift";
const ARRIVING_FADE: &str = "lightbox-arriving-fade";
const LEAVING_SHIFT: &str = "lightbox-leaving-shift";
const LEAVING_FADE: &str = "lightbox-leaving-fade";
const TURN_TRAVEL: f32 = 30.0;
const KEY_PAN: f32 = 64.0;
const MIDDLE: usize = 1;

pub(crate) struct Chrome {
    pub(crate) top: Element,
    pub(crate) middle: Element,
    pub(crate) bottom: Element,
    pub(crate) gutter: f32,
}

pub(crate) struct Stage {
    at: usize,
    count: usize,
    face: Face,
    under: Option<ImageSource>,
    natural: Option<Size>,
    gutter: f32,
    chrome: Option<[Element; 3]>,
    menu: Box<dyn Fn() -> Vec<MenuItem>>,
    dismiss: Action,
    show: Action<(usize,)>,
    zoom: Action<(bool,)>,
    copy: Action,
}

pub(crate) fn stage(face: Face, natural: Option<Size>) -> Stage {
    Stage {
        at: 0,
        count: 1,
        face,
        under: None,
        natural,
        gutter: 0.0,
        chrome: None,
        menu: Box::new(Vec::new),
        dismiss: Action::default(),
        show: Action::default(),
        zoom: Action::default(),
        copy: Action::default(),
    }
}

impl Stage {
    pub(crate) fn album(mut self, at: usize, count: usize) -> Stage {
        self.at = at;
        self.count = count;
        self
    }

    pub(crate) fn with_underlay(mut self, under: Option<ImageSource>) -> Stage {
        self.under = under;
        self
    }

    pub(crate) fn chrome(mut self, chrome: Chrome) -> Stage {
        self.gutter = chrome.gutter;
        self.chrome = Some([chrome.top, chrome.middle, chrome.bottom]);
        self
    }

    pub(crate) fn menu(mut self, menu: impl Fn() -> Vec<MenuItem> + 'static) -> Stage {
        self.menu = Box::new(menu);
        self
    }

    pub(crate) fn on_dismiss(mut self, dismiss: Action) -> Stage {
        self.dismiss = dismiss;
        self
    }

    pub(crate) fn on_show(mut self, show: Action<(usize,)>) -> Stage {
        self.show = show;
        self
    }

    pub(crate) fn on_zoom(mut self, zoom: Action<(bool,)>) -> Stage {
        self.zoom = zoom;
        self
    }

    pub(crate) fn on_copy(mut self, copy: Action) -> Stage {
        self.copy = copy;
        self
    }
}

impl View for Stage {
    fn build(mut self) -> Element {
        let chrome = self.chrome.take().map(Vec::from).unwrap_or_default();
        Element::with_children(self, chrome)
    }
}

#[derive(Default)]
pub(crate) struct StageState {
    framing: Option<Framing>,
    grab: Option<Grab>,
    pinch: Option<f32>,
    snap: bool,
    started: Option<Instant>,
    menu: ContextMenu,
    drawn: Option<Drawn>,
    leaving: Option<Leaving>,
    reported: Option<usize>,
}

#[derive(Clone, Copy)]
struct Grab {
    from: Point,
    at: Point,
    dragged: bool,
    on_picture: bool,
}

struct Drawn {
    at: usize,
    face: Face,
    under: Option<ImageSource>,
    rect: Option<Rect>,
}

struct Leaving {
    face: Face,
    under: Option<ImageSource>,
    rect: Rect,
    toward: f32,
    started: Option<Instant>,
}

impl StageState {
    fn steady(&self) -> bool {
        self.pinch.is_none() && !self.dragging()
    }

    fn dragging(&self) -> bool {
        self.grab.is_some_and(|grab| grab.dragged)
    }

    fn zoomed(&self) -> bool {
        self.framing.as_ref().is_some_and(Framing::is_zoomed)
    }
}

impl Widget for Stage {
    type State = StageState;

    fn layout(&self) -> Layout {
        Layout::column().size(Length::FILL, Length::FILL)
    }

    fn behavior(&self, _state: &StageState) -> Behavior {
        Behavior::FOCUSABLE | Behavior::TAKES_FOCUS | Behavior::AUTOFOCUS | Behavior::CLIPS
    }

    fn paint(&self, state: &mut StageState, ctx: &mut PaintCtx<'_>) {
        let bounds = ctx.bounds();
        self.turned(state, ctx);
        paint_leaving(state, bounds.origin, ctx);
        let room = self.room(bounds, ctx.child_rect(MIDDLE));
        let target = settled(state, self.natural, bounds.size, room).map(Framing::picture);
        let rect = target.map(|target| {
            if std::mem::take(&mut state.snap) {
                ctx.jump(PICTURE, target);
            }
            let curve = match state.steady() {
                true => motion::GLIDE,
                false => motion::DRAG,
            };
            ctx.animate_curve(PICTURE, target, curve)
        });
        if let Some(rect) = rect {
            let shift = ctx.animate_curve(ARRIVING_SHIFT, 0.0_f32, motion::ROLL_IN);
            let fade = ctx.animate_curve(ARRIVING_FADE, 1.0_f32, motion::ROLL_IN);
            let unveil = ctx.animate_curve(UNVEIL, 1.0_f32, motion::UNVEIL);
            let shown = rect.translate(Point::new(bounds.x() + shift, bounds.y()));
            let started = &mut state.started;
            ctx.with_opacity(fade, |ctx| {
                draw(&self.face, self.under.as_ref(), shown, unveil, started, ctx);
            });
        }
        state.drawn = Some(Drawn {
            at: self.at,
            face: self.face.clone(),
            under: self.under.clone(),
            rect,
        });
        state.menu.paint(ctx);
    }

    fn event(&self, state: &mut StageState, event: &Event, ctx: &mut EventCtx<'_>) {
        if state.menu.event(event, ctx) {
            return;
        }
        self.handle(state, event, ctx);
        let zoomed = state.zoomed().then_some(self.at);
        if zoomed != state.reported {
            state.reported = zoomed;
            ctx.act(&self.zoom, (zoomed.is_some(),));
        }
    }

    fn cursor(&self, state: &StageState, bounds: Rect, point: Point) -> Option<CursorShape> {
        if state.dragging() {
            return Some(CursorShape::Grabbing);
        }
        let framing = state.framing.as_ref()?;
        (framing.is_zoomed() && framing.contains(point - bounds.origin))
            .then_some(CursorShape::Grab)
    }
}

impl Stage {
    fn room(&self, bounds: Rect, middle: Option<Rect>) -> Rect {
        let Some(middle) = middle else {
            return Rect::from_origin_size(Point::ZERO, bounds.size);
        };
        Rect::new(
            middle.x() - bounds.x() + self.gutter,
            middle.y() - bounds.y(),
            (middle.width() - 2.0 * self.gutter).max(0.0),
            middle.height(),
        )
    }

    fn turned(&self, state: &mut StageState, ctx: &mut PaintCtx<'_>) {
        let Some(drawn) = state.drawn.take() else {
            return;
        };
        if drawn.at == self.at {
            if !drawn.face.is_drawn() && self.face.is_drawn() {
                ctx.jump(UNVEIL, 0.0_f32);
            }
            return;
        }
        let toward = match self.at > drawn.at {
            true => 1.0,
            false => -1.0,
        };
        let started = state.started.take();
        if let Some(rect) = drawn.rect {
            state.leaving = Some(Leaving {
                face: drawn.face,
                under: drawn.under,
                rect,
                toward,
                started,
            });
            ctx.jump(LEAVING_SHIFT, 0.0_f32);
            ctx.jump(LEAVING_FADE, 1.0_f32);
        }
        state.framing = None;
        state.pinch = None;
        ctx.jump(ARRIVING_SHIFT, toward * TURN_TRAVEL);
        ctx.jump(ARRIVING_FADE, 0.0_f32);
        ctx.jump(UNVEIL, 1.0_f32);
    }

    fn handle(&self, state: &mut StageState, event: &Event, ctx: &mut EventCtx<'_>) {
        if let Event::Command(Command::Copy) = event {
            ctx.act(&self.copy, ());
            ctx.set_handled();
            return;
        }
        let origin = ctx.bounds().origin;
        let Some(framing) = state.framing.as_mut() else {
            if let Event::KeyPressed { key, modifiers, .. } = *event {
                self.pressed_away(key, modifiers, ctx);
            }
            return;
        };
        match *event {
            Event::PointerPressed {
                position,
                button: PointerButton::Primary,
                ..
            } => {
                let local = position - origin;
                let on_picture = framing.contains(local);
                if on_picture && ctx.presses() % 2 == 0 {
                    framing.toggle(local);
                    ctx.request_paint();
                }
                state.grab = Some(Grab {
                    from: position,
                    at: position,
                    dragged: false,
                    on_picture,
                });
                ctx.request_focus();
                ctx.capture_pointer();
                ctx.set_handled();
            }
            Event::PointerPressed {
                position,
                button: PointerButton::Secondary,
                ..
            } if state.grab.is_none() && framing.contains(position - origin) => {
                state.menu.open((self.menu)(), position, ctx);
            }
            Event::PointerMoved(position) => {
                let Some(grab) = state.grab.as_mut() else {
                    return;
                };
                let travelled = position - grab.from;
                if !grab.dragged && travelled.x.hypot(travelled.y) > DRAG_SLOP {
                    grab.dragged = true;
                }
                if grab.dragged {
                    framing.pan(position - grab.at);
                    ctx.request_paint();
                }
                grab.at = position;
            }
            Event::PointerReleased {
                position,
                button: PointerButton::Primary,
                ..
            } => {
                ctx.release_pointer();
                let Some(grab) = state.grab.take() else {
                    return;
                };
                ctx.set_handled();
                ctx.request_paint();
                if !grab.dragged && !grab.on_picture && !framing.contains(position - origin) {
                    ctx.act(&self.dismiss, ());
                }
            }
            Event::Scroll {
                position,
                delta,
                modifiers,
                source,
            } => {
                match (source, modifiers.control) {
                    (ScrollSource::Wheel, _) | (_, true) => {
                        framing.notches(delta.zoom(), position - origin);
                    }
                    (ScrollSource::Continuous(_), false) => framing.pan(delta.content()),
                }
                ctx.request_paint();
                ctx.set_handled();
            }
            Event::Gesture {
                position,
                gesture:
                    Gesture::Pinch {
                        phase,
                        scale,
                        delta,
                        ..
                    },
            } => {
                match phase {
                    GesturePhase::Began => state.pinch = Some(framing.scale()),
                    GesturePhase::Moved => {
                        if let Some(from) = state.pinch {
                            framing.pinched(from, scale, position - origin);
                            framing.pan(delta);
                        }
                    }
                    GesturePhase::Ended | GesturePhase::Cancelled => state.pinch = None,
                }
                ctx.request_paint();
                ctx.set_handled();
            }
            Event::KeyPressed { key, modifiers, .. } => {
                if zoom_key(framing, key, modifiers) {
                    ctx.request_paint();
                    ctx.set_handled();
                    return;
                }
                if let Some(nudge) = nudge(framing, key, modifiers) {
                    framing.pan(nudge);
                    ctx.request_paint();
                    ctx.set_handled();
                    return;
                }
                self.pressed_away(key, modifiers, ctx);
            }
            Event::Command(Command::ContextMenu) => {
                let size = ctx.bounds().size;
                let shown = framing
                    .picture()
                    .intersection(&Rect::from_origin_size(Point::ZERO, size));
                state.menu.open_by_keys((self.menu)(), shown, ctx);
            }
            Event::Command(command) => {
                match command {
                    Command::ZoomIn => framing.zoom_in(),
                    Command::ZoomOut => framing.zoom_out(),
                    Command::ZoomReset => framing.fit(),
                    _ => return,
                }
                ctx.request_paint();
                ctx.set_handled();
            }
            _ => {}
        }
    }

    fn pressed_away(&self, key: Key, modifiers: Modifiers, ctx: &mut EventCtx<'_>) {
        if modifiers.control || modifiers.alt || modifiers.logo {
            return;
        }
        let last = self.count.saturating_sub(1);
        let target = match key {
            Key::Escape => {
                ctx.act(&self.dismiss, ());
                ctx.set_handled();
                return;
            }
            Key::ArrowLeft | Key::PageUp => self.at.saturating_sub(1),
            Key::ArrowRight | Key::PageDown => (self.at + 1).min(last),
            Key::Home => 0,
            Key::End => last,
            _ => return,
        };
        if target != self.at {
            ctx.act(&self.show, (target,));
        }
        ctx.set_handled();
    }
}

fn draw(
    face: &Face,
    under: Option<&ImageSource>,
    rect: Rect,
    unveil: f32,
    started: &mut Option<Instant>,
    ctx: &mut PaintCtx<'_>,
) {
    if let Some(under) = under {
        ctx.draw_image(rect, under.clone());
    }
    ctx.with_opacity(unveil, |ctx| match face {
        Face::Still(source) => ctx.draw_image(rect, source.clone()),
        Face::Moving(frames) => frames.paint(started, rect, ctx),
        Face::Waiting | Face::Failed => {}
    });
}

fn paint_leaving(state: &mut StageState, origin: Point, ctx: &mut PaintCtx<'_>) {
    let Some(leaving) = state.leaving.as_mut() else {
        return;
    };
    let shift = ctx.animate_curve(
        LEAVING_SHIFT,
        -leaving.toward * TURN_TRAVEL,
        motion::ROLL_OUT,
    );
    let fade = ctx.animate_curve(LEAVING_FADE, 0.0_f32, motion::ROLL_OUT);
    let rect = leaving
        .rect
        .translate(Point::new(origin.x + shift, origin.y));
    ctx.with_opacity(fade, |ctx| {
        draw(
            &leaving.face,
            leaving.under.as_ref(),
            rect,
            1.0,
            &mut leaving.started,
            ctx,
        );
    });
    if !ctx.is_animating(LEAVING_FADE) {
        state.leaving = None;
    }
}

fn zoom_key(framing: &mut Framing, key: Key, modifiers: Modifiers) -> bool {
    if modifiers.control || modifiers.alt || modifiers.logo {
        return false;
    }
    match key {
        Key::Char('+' | '=') => framing.zoom_in(),
        Key::Char('-' | '_') => framing.zoom_out(),
        Key::Char('0' | 'f' | 'F') => framing.fit(),
        Key::Char('1') => framing.actual_size(),
        _ => return false,
    }
    true
}

fn nudge(framing: &Framing, key: Key, modifiers: Modifiers) -> Option<Point> {
    if !framing.is_zoomed() || !framing.overflows() || modifiers.control || modifiers.alt {
        return None;
    }
    match key {
        Key::ArrowLeft => Some(Point::new(KEY_PAN, 0.0)),
        Key::ArrowRight => Some(Point::new(-KEY_PAN, 0.0)),
        Key::ArrowUp => Some(Point::new(0.0, KEY_PAN)),
        Key::ArrowDown => Some(Point::new(0.0, -KEY_PAN)),
        _ => None,
    }
}

fn settled(
    state: &mut StageState,
    natural: Option<Size>,
    bounds: Size,
    room: Rect,
) -> Option<&Framing> {
    let natural = natural.filter(|natural| !natural.is_empty())?;
    let framing = match state.framing.as_mut() {
        Some(framing) => {
            framing.show(natural);
            framing
        }
        None => {
            state.snap = true;
            state.framing.insert(Framing::new(natural))
        }
    };
    state.snap |= framing.fit_into(bounds, room);
    Some(framing)
}
