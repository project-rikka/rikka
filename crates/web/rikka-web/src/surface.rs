use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rikka_engine_protocol::messages::{
    CommitText, DragEnded, KeyEvent, PointerEvent, TouchpadPinchEvent, TouchpadScrollEvent,
    WheelEvent, pointer_event, to_engine, touchpad_pinch_event, touchpad_scroll_event,
};
use rikka_input::Chord;
use rikka_types::{
    CursorShape, KeyCode, Modifiers, Point, PointerButton, Rect, SCROLL_LINE, Size, TextTarget,
};
use rikka_ui::{
    Accept, Action, Behavior, DragAction, DragEnd, DragIcon, DragOffer, DragStart, Element, Event,
    EventCtx, Feed, Gesture, GesturePhase, ImageSource, IntoHandler, Layout, PaintCtx, ScrollPhase,
    ScrollSource, Sprite, Style, Styled, View as _, Widget, emerge,
};

use crate::display::input::{
    self, NOTCH, beyond_dom_keys, compose, device_point, dom_key, drag_actions, wire_actions,
};
use crate::display::{
    self, Change, Content, Cursor, Desired, Hover, IncomingDrag, Picture, Popup, View, ViewId,
    ViewShared, ViewState, now_nanos,
};
use crate::runtime::EngineWindow;
use crate::session::Session;

const FLING_WINDOW: Duration = Duration::from_millis(60);
const SMALLEST_REDUCTION: f32 = 0.25;

type PassThrough = Arc<dyn Fn(&Event) -> bool + Send + Sync>;
type Observer = Arc<dyn Fn(&Event) + Send + Sync>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NavigationButton {
    Back,
    Forward,
}

impl NavigationButton {
    fn from_button(button: PointerButton) -> Option<NavigationButton> {
        match button {
            PointerButton::Back => Some(NavigationButton::Back),
            PointerButton::Forward => Some(NavigationButton::Forward),
            _ => None,
        }
    }
}

#[must_use]
#[derive(rikka_ui::Widget)]
pub struct WebSurface {
    view: View,
    least: Option<Size>,
    #[debug]
    reserved: Vec<Chord>,
    yielding: Option<PassThrough>,
    observer: Option<Observer>,
    on_press: Action,
    on_navigation_button: Action<(NavigationButton,)>,
    #[style]
    style: Style,
}

#[derive(Debug, Default)]
pub struct WebSurfaceState {
    view: Option<View>,
    watching: bool,
    pointer: PointerState,
    held: Vec<KeyCode>,
    locked: bool,
    dragging_out: bool,
    dropping: Option<IncomingDrag>,
}

#[derive(Debug, Default)]
struct PointerState {
    pressed: Vec<PointerButton>,
    position: Option<Point>,
    modifiers: Modifiers,
    scrolled: VecDeque<(Instant, Point)>,
    pinched: Option<f32>,
}

pub fn web_view(session: &Session) -> WebSurface {
    WebSurface::of(session.view().clone())
}

pub fn engine_view(window: &EngineWindow) -> WebSurface {
    WebSurface::of(window.view().clone())
}

impl WebSurface {
    fn of(view: View) -> WebSurface {
        WebSurface {
            view,
            least: None,
            reserved: Vec::new(),
            yielding: None,
            observer: None,
            on_press: Action::default(),
            on_navigation_button: Action::default(),
            style: Style::default(),
        }
    }

    /// The room the page gets at least; a smaller surface shows it reduced.
    pub fn at_least(mut self, width: f32, height: f32) -> WebSurface {
        self.least = Some(Size::new(width, height));
        self
    }

    fn reduction(&self, room: Size) -> f32 {
        self.least.map_or(1.0, |least| {
            (room.width / least.width)
                .min(room.height / least.height)
                .clamp(SMALLEST_REDUCTION, 1.0)
        })
    }

    pub fn reserve_shortcuts(mut self, chords: impl IntoIterator<Item = Chord>) -> WebSurface {
        self.reserved.extend(chords);
        self
    }

    pub fn pass_through(
        mut self,
        yielded: impl Fn(&Event) -> bool + Send + Sync + 'static,
    ) -> WebSurface {
        self.yielding = Some(Arc::new(yielded));
        self
    }

    /// Tells `observer` every event the page is given.
    pub fn observe_input(
        mut self,
        observer: impl Fn(&Event) + Send + Sync + 'static,
    ) -> WebSurface {
        self.observer = Some(Arc::new(observer));
        self
    }

    pub fn on_press<Marker>(mut self, handler: impl IntoHandler<(), (), Marker>) -> WebSurface {
        self.on_press = Action::new(handler);
        self
    }

    pub fn on_navigation_button<Marker>(
        mut self,
        handler: impl IntoHandler<(NavigationButton,), (), Marker>,
    ) -> WebSurface {
        self.on_navigation_button = Action::new(handler);
        self
    }

    fn navigation(&self, event: &Event) -> Option<(NavigationButton, bool)> {
        if !self.on_navigation_button.is_set() {
            return None;
        }
        match event {
            Event::PointerPressed { button, .. } => {
                Some((NavigationButton::from_button(*button)?, true))
            }
            Event::PointerReleased { button, .. } => {
                Some((NavigationButton::from_button(*button)?, false))
            }
            _ => None,
        }
    }

    fn reserves(&self, event: &Event) -> bool {
        let (Event::KeyPressed { key, modifiers, .. } | Event::KeyReleased { key, modifiers, .. }) =
            event
        else {
            return false;
        };
        self.reserved
            .iter()
            .any(|chord| chord.matches(*modifiers, *key))
    }

    fn follow_view(&self, state: &mut WebSurfaceState) {
        if state.view.as_ref() != Some(&self.view) {
            *state = WebSurfaceState {
                view: Some(self.view.clone()),
                ..WebSurfaceState::default()
            };
        }
    }

    fn follow_lock(&self, state: &mut WebSurfaceState, ctx: &mut EventCtx<'_>) {
        let locked = self.view.shared().state().locked;
        if locked && !state.locked {
            ctx.lock_pointer();
        } else if !locked && state.locked {
            ctx.release_pointer();
        }
        state.locked = locked;
    }

    fn deliver(&self, state: &mut WebSurfaceState, event: &Event, ctx: &mut EventCtx<'_>) -> bool {
        match event {
            Event::PointerPressed { .. } => self.view.give_keyboard(None),
            Event::PointerTravelled(delta) => {
                if !state.locked {
                    return false;
                }
                let scale = self.view.shared().state().desired.scale;
                self.view.send(|view| {
                    to_engine::Message::Pointer(PointerEvent {
                        view,
                        time: now_nanos(),
                        kind: pointer_event::Kind::Relative.into(),
                        position: Some(device_point(
                            state.pointer.position.unwrap_or_default(),
                            scale,
                        )),
                        delta: Some(device_point(*delta, scale)),
                        modifiers: Some(input::modifiers(state.pointer.modifiers)),
                        ..PointerEvent::default()
                    })
                });
                return true;
            }
            _ => {}
        }
        deliver_pointer(&self.view, &mut state.pointer, state.locked, event, ctx)
            || self.deliver_keyboard(state, event)
            || self.deliver_drag(state, event, ctx)
    }

    fn deliver_keyboard(&self, state: &mut WebSurfaceState, event: &Event) -> bool {
        match event {
            Event::FocusGained => {
                self.view.set_focused(true);
                return true;
            }
            Event::FocusLost => {
                state.held.clear();
                self.view.set_focused(false);
                return true;
            }
            _ => {}
        }
        let Some(view) = self.view.keyboard() else {
            return false;
        };
        let message = match event {
            Event::KeyPressed {
                key,
                code,
                modifiers,
                ..
            }
            | Event::KeyReleased {
                key,
                code,
                modifiers,
                ..
            } => {
                state.pointer.modifiers = *modifiers;
                let pressed = matches!(event, Event::KeyPressed { .. });
                let held = state.held.contains(code);
                match (pressed, held) {
                    (true, false) => state.held.push(*code),
                    (false, true) => state.held.retain(|held| held != code),
                    _ => {}
                }
                if let Some(character) = beyond_dom_keys(*key) {
                    if pressed {
                        self.view
                            .hub()
                            .send(to_engine::Message::CommitText(CommitText {
                                view,
                                text: character.to_string(),
                            }));
                    }
                    return true;
                }
                to_engine::Message::Key(KeyEvent {
                    view,
                    time: now_nanos(),
                    pressed,
                    repeat: pressed && held,
                    code: code.evdev(),
                    key: dom_key(*key),
                    modifiers: Some(input::modifiers(*modifiers)),
                })
            }
            Event::Preedit { text, cursor } => {
                to_engine::Message::Compose(compose(view, text.clone(), cursor.clone()))
            }
            Event::Commit(text) => to_engine::Message::CommitText(CommitText {
                view,
                text: text.clone(),
            }),
            _ => return false,
        };
        self.view.hub().send(message);
        true
    }

    fn deliver_drag(
        &self,
        state: &mut WebSurfaceState,
        event: &Event,
        ctx: &mut EventCtx<'_>,
    ) -> bool {
        let origin = ctx.bounds().origin;
        let scale = self.view.shared().state().desired.scale;
        let modifiers = input::modifiers(state.pointer.modifiers);
        let hover = |at: Point| Hover {
            position: device_point(at - origin, scale),
            modifiers,
        };
        match event {
            Event::DragMoved { position, offer } => {
                match &state.dropping {
                    Some(incoming) => incoming.hover(hover(*position)),
                    None => {
                        self.view.shared().state().accepted = Default::default();
                        state.dropping = Some(IncomingDrag::enter(
                            &self.view,
                            offer.clone(),
                            wire_actions(offer.source_actions()),
                            hover(*position),
                        ));
                    }
                }
                self.accept_drop(offer, ctx);
            }
            Event::DragLeft => {
                if let Some(incoming) = state.dropping.take() {
                    incoming.leave();
                }
            }
            Event::DragDropped { position, .. } => {
                if let Some(incoming) = state.dropping.take() {
                    incoming.drop_here(hover(*position));
                }
            }
            Event::DragEnded(end) => {
                if !std::mem::take(&mut state.dragging_out) {
                    return false;
                }
                let action = match end {
                    DragEnd::Landed(DragAction::Move) => rikka_ui::DragActions::MOVE,
                    DragEnd::Landed(DragAction::Copy | DragAction::Ask) => {
                        rikka_ui::DragActions::COPY
                    }
                    DragEnd::Nowhere | DragEnd::Aborted => rikka_ui::DragActions::NONE,
                };
                self.end_drag(action);
            }
            _ => return false,
        }
        true
    }

    fn accept_drop(&self, offer: &DragOffer, ctx: &mut EventCtx<'_>) {
        let accepted = self.view.shared().state().accepted;
        let preferred = match (accepted.r#move, accepted.copy || accepted.link) {
            (true, false) => DragAction::Move,
            (_, true) => DragAction::Copy,
            (false, false) => return,
        };
        if let Some(mime) = offer.mimes().first() {
            ctx.accept_drag(Accept::new(mime.clone(), offer.source_actions(), preferred));
        }
    }

    fn end_drag(&self, action: rikka_ui::DragActions) {
        self.view.send(|view| {
            to_engine::Message::DragEnded(DragEnded {
                view,
                action: Some(wire_actions(action)),
            })
        });
    }

    fn start_drag(&self, state: &mut WebSurfaceState, ctx: &mut EventCtx<'_>) {
        let (drag, scale) = {
            let mut view = self.view.shared().state();
            (view.drag.take(), view.desired.scale)
        };
        let Some(drag) = drag else {
            return;
        };
        if state.dragging_out || state.pointer.pressed.is_empty() {
            self.end_drag(rikka_ui::DragActions::NONE);
            return;
        }
        let (size, hotspot) =
            drag.image
                .as_ref()
                .map_or((Size::new(1.0, 1.0), Point::ZERO), |image| {
                    (
                        Size::new(image.width as f32 / scale, image.height as f32 / scale),
                        Point::new(image.hotspot.x / scale, image.hotspot.y / scale),
                    )
                });
        let image = drag.image;
        let icon = DragIcon::new(size, hotspot, ctx.theme().clone(), move || match &image {
            Some(image) => Element::new(FeedImage::new(image.feed.clone())),
            None => Element::empty(),
        });
        ctx.start_drag(DragStart::new(drag.offer, icon).actions(drag_actions(drag.actions)));
        state.dragging_out = true;
        state.pointer.pressed.clear();
    }

    fn follow_screen(&self, window: Size) {
        let scale = self.view.shared().state().desired.scale;
        let hub = self.view.hub();
        if hub.adopt_screen(window, scale) {
            hub.send(display::screens(display::screen(window, scale)));
        }
    }
}

fn deliver_pointer(
    view: &View,
    state: &mut PointerState,
    locked: bool,
    event: &Event,
    ctx: &mut EventCtx<'_>,
) -> bool {
    let Some(id) = view.id() else {
        return false;
    };
    let scale = view.shared().state().desired.scale;
    let origin = ctx.bounds().origin;
    let time = now_nanos();
    let local = |at: Point| device_point(at - origin, scale);
    let pointer = |kind: pointer_event::Kind, at: Point, modifiers: Modifiers| PointerEvent {
        view: id,
        time,
        kind: kind.into(),
        position: Some(local(at)),
        modifiers: Some(input::modifiers(modifiers)),
        ..PointerEvent::default()
    };
    let message = match event {
        Event::PointerMoved(at) => {
            state.position = Some(*at - origin);
            to_engine::Message::Pointer(pointer(pointer_event::Kind::Move, *at, state.modifiers))
        }
        Event::PointerLeft | Event::PointerExited => {
            state.position = None;
            to_engine::Message::Pointer(PointerEvent {
                position: None,
                ..pointer(pointer_event::Kind::Leave, origin, state.modifiers)
            })
        }
        Event::PointerPressed {
            position,
            button,
            modifiers,
        }
        | Event::PointerReleased {
            position,
            button,
            modifiers,
        } => {
            let Some(wire) = input::button(*button) else {
                return false;
            };
            state.modifiers = *modifiers;
            let kind = match matches!(event, Event::PointerPressed { .. }) {
                true => {
                    ctx.capture_pointer();
                    if !state.pressed.contains(button) {
                        state.pressed.push(*button);
                    }
                    pointer_event::Kind::Press
                }
                false => {
                    state.pressed.retain(|pressed| pressed != button);
                    if state.pressed.is_empty() && !locked {
                        ctx.release_pointer();
                    }
                    pointer_event::Kind::Release
                }
            };
            to_engine::Message::Pointer(PointerEvent {
                button: wire.into(),
                ..pointer(kind, *position, *modifiers)
            })
        }
        Event::Scroll {
            position,
            delta,
            modifiers,
            source,
        } => {
            state.modifiers = *modifiers;
            scroll(
                state,
                id,
                time,
                local(*position),
                delta.offset(),
                *source,
                scale,
            )
        }
        Event::Gesture { position, gesture } => {
            let position = Some(local(*position));
            match *gesture {
                Gesture::Pinch { phase, scale, .. } => {
                    let before = state.pinched.unwrap_or(1.0);
                    state.pinched = (phase == GesturePhase::Moved).then_some(scale);
                    to_engine::Message::TouchpadPinch(TouchpadPinchEvent {
                        view: id,
                        time,
                        phase: match phase {
                            GesturePhase::Began => touchpad_pinch_event::Phase::Begin,
                            GesturePhase::Moved => touchpad_pinch_event::Phase::Update,
                            GesturePhase::Ended | GesturePhase::Cancelled => {
                                touchpad_pinch_event::Phase::End
                            }
                        }
                        .into(),
                        position,
                        scale: scale / before,
                        modifiers: Some(input::modifiers(state.modifiers)),
                    })
                }
                Gesture::Hold {
                    phase: GesturePhase::Began,
                    ..
                } => to_engine::Message::TouchpadScroll(TouchpadScrollEvent {
                    view: id,
                    time,
                    phase: touchpad_scroll_event::Phase::Hold.into(),
                    position,
                    delta: Some(Default::default()),
                    modifiers: Some(input::modifiers(state.modifiers)),
                }),
                Gesture::Hold { .. } => return true,
                Gesture::Swipe { .. } => return false,
            }
        }
        _ => return false,
    };
    view.hub().send(message);
    true
}

fn scroll(
    state: &mut PointerState,
    view: ViewId,
    time: u64,
    position: rikka_engine_protocol::messages::Point,
    offset: Point,
    source: ScrollSource,
    scale: f32,
) -> to_engine::Message {
    let modifiers = Some(input::modifiers(state.modifiers));
    let ScrollSource::Continuous(phase) = source else {
        let notches = |offset: f32| (offset / SCROLL_LINE * NOTCH).round() as i32;
        return to_engine::Message::Wheel(WheelEvent {
            view,
            time,
            position: Some(position),
            notches_x: notches(offset.x),
            notches_y: notches(offset.y),
            modifiers,
        });
    };
    let now = Instant::now();
    if phase == ScrollPhase::Began {
        state.scrolled.clear();
    }
    let (phase, delta) = match phase {
        ScrollPhase::Began | ScrollPhase::Moved => {
            state.scrolled.push_back((now, offset));
            (touchpad_scroll_event::Phase::Move, offset)
        }
        ScrollPhase::Ended => (
            touchpad_scroll_event::Phase::Fling,
            velocity(&mut state.scrolled, now),
        ),
    };
    to_engine::Message::TouchpadScroll(TouchpadScrollEvent {
        view,
        time,
        phase: phase.into(),
        position: Some(position),
        delta: Some(device_point(delta, scale)),
        modifiers,
    })
}

fn velocity(scrolled: &mut VecDeque<(Instant, Point)>, now: Instant) -> Point {
    while scrolled
        .front()
        .is_some_and(|(at, _)| now.duration_since(*at) > FLING_WINDOW)
    {
        scrolled.pop_front();
    }
    let Some((first, _)) = scrolled.front() else {
        return Point::ZERO;
    };
    let elapsed = now.duration_since(*first).as_secs_f32();
    let distance = scrolled
        .drain(..)
        .fold(Point::ZERO, |total, (_, offset)| total + offset);
    match elapsed > 0.0 {
        true => Point::new(distance.x / elapsed, distance.y / elapsed),
        false => Point::ZERO,
    }
}

fn draw_content(shared: &ViewShared, ctx: &mut PaintCtx<'_>) {
    let content = shared.state().content;
    let (source, width, height) = match content {
        Content::Empty => return,
        Content::Imported { width, height } => (
            ImageSource::Imported(shared.imported.clone()),
            width,
            height,
        ),
        Content::Feed { width, height } => (ImageSource::Feed(shared.feed.clone()), width, height),
    };
    let origin = ctx.bounds().origin;
    let scale = ctx.scale();
    ctx.draw_sprite(Sprite::new(
        Rect::new(
            origin.x,
            origin.y,
            width as f32 / scale,
            height as f32 / scale,
        ),
        source,
    ));
}

fn draw_cursor(cursor: &Cursor, pointer: Option<Point>, ctx: &mut PaintCtx<'_>) {
    let (Cursor::Image(picture), Some(pointer)) = (cursor, pointer) else {
        return;
    };
    let origin = ctx.bounds().origin;
    let scale = ctx.scale();
    let Picture {
        feed,
        width,
        height,
        hotspot,
    } = picture;
    ctx.draw_sprite(Sprite::new(
        Rect::new(
            origin.x + pointer.x - hotspot.x / scale,
            origin.y + pointer.y - hotspot.y / scale,
            *width as f32 / scale,
            *height as f32 / scale,
        ),
        ImageSource::Feed(feed.clone()),
    ));
}

fn cursor_shape(view: &View) -> CursorShape {
    match view.shared().state().cursor {
        Cursor::Named(shape) => shape,
        Cursor::Image(_) => CursorShape::Hidden,
    }
}

impl Widget for WebSurface {
    type State = WebSurfaceState;

    fn layout(&self) -> Layout {
        Layout::DEFAULT.with(&self.style)
    }

    fn behavior(&self, _state: &WebSurfaceState) -> Behavior {
        Behavior::FOCUSABLE
            | Behavior::TAKES_TAB
            | Behavior::TAKES_FOCUS
            | Behavior::TRACKS_HOVER
            | Behavior::TRACKS_PLACE
            | Behavior::CATCHES_DROPS
            | Behavior::CLIPS
    }

    fn build(&self, _state: &mut WebSurfaceState) -> Vec<Element> {
        let view = self.view.shared().state();
        let desired = view.desired;
        view.popups
            .iter()
            .filter(|popup| popup.view.shared().state().desired.visible)
            .map(|popup| {
                popup_element(
                    &self.view,
                    popup,
                    Point::new(desired.x as f32, desired.y as f32),
                )
            })
            .collect()
    }

    fn paint(&self, state: &mut WebSurfaceState, ctx: &mut PaintCtx<'_>) {
        self.follow_view(state);
        let bounds = ctx.bounds();
        if bounds.is_empty() {
            return;
        }
        let shared = Arc::clone(self.view.shared());
        if !state.watching {
            let handle = ctx.handle();
            shared.watch(move |change| match change {
                Change::Looks => handle.repaint(),
                Change::Popups => handle.rebuild(),
            });
            state.watching = true;
            ctx.request_build();
        }
        self.view
            .place(bounds, ctx.scale(), self.reduction(bounds.size));
        ctx.pulse(shared.pulse());
        let cursor = shared.state().cursor.clone();
        let pointer = state.pointer.position;
        ctx.clipped(bounds, |ctx| {
            draw_content(&shared, ctx);
            draw_cursor(&cursor, pointer, ctx);
        });
    }

    fn event(&self, state: &mut WebSurfaceState, event: &Event, ctx: &mut EventCtx<'_>) {
        self.follow_view(state);
        if matches!(event, Event::PointerPressed { .. }) {
            ctx.act(&self.on_press, ());
        }
        if let Some((button, pressed)) = self.navigation(event) {
            ctx.set_handled();
            if pressed {
                ctx.act(&self.on_navigation_button, (button,));
            }
            return;
        }
        if self.yielding.as_ref().is_some_and(|yielded| yielded(event)) || self.reserves(event) {
            return;
        }
        if matches!(event, Event::PointerPressed { .. } | Event::FocusGained) {
            self.follow_screen(ctx.viewport());
        }
        self.follow_lock(state, ctx);
        self.start_drag(state, ctx);
        if !self.deliver(state, event, ctx) {
            return;
        }
        if let Some(observer) = &self.observer {
            observer(event);
        }
        if matches!(self.view.shared().state().cursor, Cursor::Image(_)) {
            ctx.request_paint();
        }
        ctx.set_handled();
    }

    fn cursor(
        &self,
        _state: &WebSurfaceState,
        _bounds: Rect,
        _point: Point,
    ) -> Option<CursorShape> {
        Some(cursor_shape(&self.view))
    }

    fn text_target(&self, _state: &WebSurfaceState) -> Option<TextTarget> {
        let root = self.view.shared().state();
        let popup = root.keyboard.and_then(|keyboard| {
            root.popups
                .iter()
                .find(|popup| popup.view.id() == Some(keyboard))
                .map(|popup| popup.view.clone())
        });
        match popup {
            Some(popup) => target_in(&popup.shared().state(), &root),
            None => target_in(&root, &root),
        }
    }
}

fn target_in(view: &ViewState, root: &ViewState) -> Option<TextTarget> {
    if !view.takes_text {
        return None;
    }
    let scale = root.desired.scale;
    let offset = |at: fn(&Desired) -> i32| (at(&view.desired) - at(&root.desired)) as f32;
    let caret = view.caret.map_or(Rect::new(0.0, 0.0, 1.0, 1.0), |caret| {
        Rect::new(
            (caret.origin.x + offset(|desired| desired.x)) / scale,
            (caret.origin.y + offset(|desired| desired.y)) / scale,
            (caret.size.width / scale).max(1.0),
            (caret.size.height / scale).max(1.0),
        )
    });
    Some(TextTarget {
        caret,
        sensitive: view.sensitive,
        session: view.text_session,
    })
}

fn popup_element(root: &View, popup: &Popup, origin: Point) -> Element {
    let desired = popup.view.shared().state().desired;
    let scale = desired.scale;
    let surface = PopupSurface {
        root: root.clone(),
        view: popup.view.clone(),
        style: Style::default(),
    }
    .size(desired.width as f32 / scale, desired.height as f32 / scale)
    .position(
        (desired.x as f32 - origin.x) / scale,
        (desired.y as f32 - origin.y) / scale,
    )
    .any()
    .keyed(popup.view.id());
    match popup.lingers {
        true => surface,
        false => surface.transition(emerge()),
    }
}

#[derive(rikka_ui::Widget)]
struct PopupSurface {
    root: View,
    view: View,
    #[style]
    style: Style,
}

#[derive(Default)]
struct PopupState {
    watching: bool,
    pointer: PointerState,
}

impl Widget for PopupSurface {
    type State = PopupState;

    fn layout(&self) -> Layout {
        Layout::DEFAULT.with(&self.style)
    }

    fn behavior(&self, _state: &PopupState) -> Behavior {
        Behavior::OVERLAY | Behavior::TRACKS_HOVER
    }

    fn paint(&self, state: &mut PopupState, ctx: &mut PaintCtx<'_>) {
        let shared = self.view.shared();
        if !state.watching {
            let handle = ctx.handle();
            shared.watch(move |_| handle.repaint());
            state.watching = true;
        }
        ctx.pulse(shared.pulse());
        draw_content(shared, ctx);
        let cursor = shared.state().cursor.clone();
        draw_cursor(&cursor, state.pointer.position, ctx);
    }

    fn event(&self, state: &mut PopupState, event: &Event, ctx: &mut EventCtx<'_>) {
        if matches!(event, Event::PointerPressed { .. }) {
            ctx.keep_focus();
            if self.root.shared().state().keyboard.is_some() {
                self.root.give_keyboard(self.view.id());
            }
        }
        if deliver_pointer(&self.view, &mut state.pointer, false, event, ctx) {
            ctx.set_handled();
        }
    }

    fn cursor(&self, _state: &PopupState, _bounds: Rect, _point: Point) -> Option<CursorShape> {
        Some(cursor_shape(&self.view))
    }
}

#[derive(rikka_ui::Widget)]
struct FeedImage {
    feed: Feed,
    #[style]
    style: Style,
}

impl FeedImage {
    fn new(feed: Feed) -> FeedImage {
        FeedImage {
            feed,
            style: Style::default(),
        }
    }
}

impl Widget for FeedImage {
    type State = ();

    fn layout(&self) -> Layout {
        Layout::DEFAULT.with(&self.style)
    }

    fn paint(&self, _state: &mut (), ctx: &mut PaintCtx<'_>) {
        let bounds = ctx.bounds();
        ctx.draw_sprite(Sprite::new(bounds, ImageSource::Feed(self.feed.clone())));
    }
}
