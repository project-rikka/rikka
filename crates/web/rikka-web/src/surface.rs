use std::sync::Arc;

use rikka_gecko_protocol::display::{
    Button, DRAG_MARKER, DragAction as WireAction, DragActions as WireActions, EmbedderMessage,
    Modifiers as WireModifiers, Phase, ScrollSource as WireScroll, Span, ViewId,
};
use rikka_input::Chord;
use rikka_types::{CursorShape, Key, Modifiers, Point, PointerButton, Rect, SCROLL_LINE, Size};
use rikka_ui::{
    Accept, Action, Behavior, DragAction, DragActions, DragEnd, DragIcon, DragOffer, DragStart,
    Element, Event, EventCtx, Feed, Gesture, GesturePhase, ImageSource, IntoHandler, Layout,
    PaintCtx, ScrollSource, Sprite, Style, Widget,
};

use crate::display::{Content, Cursor, View, ViewShared};
use crate::session::Session;

type PassThrough = Arc<dyn Fn(&Event) -> bool + Send + Sync>;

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
    #[debug]
    reserved: Vec<Chord>,
    yielding: Option<PassThrough>,
    retains_focus: bool,
    on_navigation_button: Action<(NavigationButton,)>,
    #[style]
    style: Style,
}

#[derive(Debug, Default)]
pub struct WebSurfaceState {
    view: Option<ViewId>,
    watching: bool,
    pressed: Vec<PointerButton>,
    pointer: Option<Point>,
    modifiers: Modifiers,
    locked: bool,
    focused: bool,
    client_focused: bool,
    dragging_out: bool,
    dropping: bool,
}

pub fn web_view(session: &Session) -> WebSurface {
    WebSurface {
        view: session.view().clone(),
        reserved: Vec::new(),
        yielding: None,
        retains_focus: false,
        on_navigation_button: Action::default(),
        style: Style::default(),
    }
}

impl WebSurface {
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

    pub fn retain_focus(mut self, retained: bool) -> WebSurface {
        self.retains_focus = retained;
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
        let id = self.view.id();
        if state.view != Some(id) {
            *state = WebSurfaceState {
                view: Some(id),
                ..WebSurfaceState::default()
            };
        }
    }

    fn release_focus(&self, state: &mut WebSurfaceState) {
        if state.client_focused && !state.focused && !self.retains_focus {
            state.client_focused = false;
            self.view.set_focused(false);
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

    fn send(&self, message: EmbedderMessage) {
        self.view.send(message);
    }

    fn deliver(&self, state: &mut WebSurfaceState, event: &Event, ctx: &mut EventCtx<'_>) -> bool {
        let view = self.view.id();
        let origin = ctx.bounds().origin;
        let local = |at: Point| Point::new(at.x - origin.x, at.y - origin.y);
        match event {
            Event::PointerMoved(at) => {
                let at = local(*at);
                state.pointer = Some(at);
                self.send(EmbedderMessage::PointerMotion {
                    view,
                    x: at.x,
                    y: at.y,
                    modifiers: modifier_bits(state.modifiers),
                });
            }
            Event::PointerLeft | Event::PointerExited => {
                state.pointer = None;
                self.send(EmbedderMessage::PointerLeave { view });
            }
            Event::PointerPressed {
                position,
                button,
                modifiers,
            } => {
                let Some(wire) = wire_button(*button) else {
                    return false;
                };
                ctx.capture_pointer();
                if !state.pressed.contains(button) {
                    state.pressed.push(*button);
                }
                state.modifiers = *modifiers;
                let at = local(*position);
                self.send(EmbedderMessage::PointerButton {
                    view,
                    x: at.x,
                    y: at.y,
                    button: wire,
                    pressed: true,
                    modifiers: modifier_bits(*modifiers),
                });
            }
            Event::PointerReleased {
                position,
                button,
                modifiers,
            } => {
                let Some(wire) = wire_button(*button) else {
                    return false;
                };
                state.pressed.retain(|pressed| pressed != button);
                if state.pressed.is_empty() && !state.locked {
                    ctx.release_pointer();
                }
                state.modifiers = *modifiers;
                let at = local(*position);
                self.send(EmbedderMessage::PointerButton {
                    view,
                    x: at.x,
                    y: at.y,
                    button: wire,
                    pressed: false,
                    modifiers: modifier_bits(*modifiers),
                });
            }
            Event::PointerTravelled(delta) => {
                if !state.locked {
                    return false;
                }
                self.send(EmbedderMessage::PointerRelative {
                    view,
                    dx: delta.x,
                    dy: delta.y,
                });
            }
            Event::Scroll {
                position,
                delta,
                modifiers,
                source,
            } => {
                let offset = delta.offset();
                if offset.x == 0.0 && offset.y == 0.0 {
                    return true;
                }
                state.modifiers = *modifiers;
                let at = local(*position);
                let (source, unit) = match source {
                    ScrollSource::Wheel => (WireScroll::Wheel, SCROLL_LINE),
                    ScrollSource::Continuous(_) => (WireScroll::Continuous, 1.0),
                };
                self.send(EmbedderMessage::Scroll {
                    view,
                    x: at.x,
                    y: at.y,
                    dx: offset.x / unit,
                    dy: offset.y / unit,
                    source,
                    modifiers: modifier_bits(*modifiers),
                });
            }
            Event::Gesture { position, gesture } => {
                let at = local(*position);
                match *gesture {
                    Gesture::Pinch { phase, scale, .. } => {
                        self.send(EmbedderMessage::Pinch {
                            view,
                            x: at.x,
                            y: at.y,
                            phase: wire_phase(phase),
                            scale,
                            modifiers: modifier_bits(state.modifiers),
                        });
                    }
                    Gesture::Hold { phase, .. } => {
                        self.send(EmbedderMessage::Hold {
                            view,
                            phase: wire_phase(phase),
                        });
                    }
                    Gesture::Swipe { .. } => return false,
                }
            }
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
                state.modifiers = *modifiers;
                self.send(EmbedderMessage::Key {
                    view,
                    pressed: matches!(event, Event::KeyPressed { .. }),
                    code: code.xkb(),
                    key: dom_key(*key),
                    modifiers: modifier_bits(*modifiers),
                });
            }
            Event::Preedit { text, cursor } => {
                self.send(EmbedderMessage::Preedit {
                    view,
                    text: text.clone(),
                    cursor: cursor.as_ref().map(|range| Span {
                        start: u32::try_from(range.start).unwrap_or(u32::MAX),
                        end: u32::try_from(range.end).unwrap_or(u32::MAX),
                    }),
                });
            }
            Event::Commit(text) => {
                self.send(EmbedderMessage::Commit {
                    view,
                    text: text.clone(),
                });
            }
            Event::FocusGained => {
                state.focused = true;
                state.client_focused = true;
                self.view.set_focused(true);
            }
            Event::FocusLost => {
                state.focused = false;
                self.release_focus(state);
            }
            Event::DragMoved { position, offer } => {
                let at = local(*position);
                match state.dropping {
                    false => {
                        state.dropping = true;
                        self.enter_drop(offer, at);
                    }
                    true => self.send(EmbedderMessage::DragMotion {
                        view,
                        x: at.x,
                        y: at.y,
                    }),
                }
                self.accept_drop(offer, ctx);
            }
            Event::DragLeft => {
                state.dropping = false;
                self.view.shared().hub().drags().incoming = None;
                self.send(EmbedderMessage::DragLeave { view });
            }
            Event::DragDropped { position, .. } => {
                state.dropping = false;
                let at = local(*position);
                self.send(EmbedderMessage::DragDrop {
                    view,
                    x: at.x,
                    y: at.y,
                });
            }
            Event::DragEnded(end) => {
                if !std::mem::take(&mut state.dragging_out) {
                    return false;
                }
                self.end_outgoing(*end);
            }
            _ => return false,
        }
        true
    }

    fn enter_drop(&self, offer: &DragOffer, at: Point) {
        let shared = self.view.shared();
        let hub = shared.hub();
        let outgoing = hub.drags().outgoing;
        let own = outgoing.filter(|serial| {
            offer.is_ours()
                && offer.offers(DRAG_MARKER)
                && offer.read(DRAG_MARKER).as_deref() == Some(&hub.marker(*serial)[..])
        });
        let serial = match own {
            Some(serial) => serial,
            None => {
                let serial = hub.next_serial();
                hub.drags().incoming = Some((serial, offer.clone()));
                serial
            }
        };
        self.send(EmbedderMessage::DragEnter {
            view: self.view.id(),
            serial,
            x: at.x,
            y: at.y,
            mimes: offer
                .mimes()
                .iter()
                .filter(|mime| *mime != DRAG_MARKER)
                .cloned()
                .collect(),
            actions: action_bits(offer.source_actions()),
            own: own.is_some(),
        });
    }

    fn accept_drop(&self, offer: &DragOffer, ctx: &mut EventCtx<'_>) {
        let preferred = match self.view.shared().state().drop_action {
            WireAction::Declined => return,
            WireAction::Move => DragAction::Move,
            WireAction::Copy | WireAction::Link => DragAction::Copy,
        };
        let Some(mime) = offer.mimes().iter().find(|mime| *mime != DRAG_MARKER) else {
            return;
        };
        ctx.accept_drag(Accept::new(mime.clone(), offer.source_actions(), preferred));
    }

    fn engine_drag(
        &self,
        state: &mut WebSurfaceState,
        event: &Event,
        ctx: &mut EventCtx<'_>,
    ) -> bool {
        let shared = Arc::clone(self.view.shared());
        let Some(drag) = shared.state().drag.clone() else {
            return false;
        };
        if state.dragging_out {
            return false;
        }
        let bounds = ctx.bounds();
        let local = |at: Point| Point::new(at.x - bounds.origin.x, at.y - bounds.origin.y);
        let view = self.view.id();
        match event {
            Event::PointerMoved(at) if bounds.contains(*at) => {
                let at = local(*at);
                state.pointer = Some(at);
                if drag.entered {
                    self.send(EmbedderMessage::DragMotion {
                        view,
                        x: at.x,
                        y: at.y,
                    });
                    return true;
                }
                if let Some(drag) = shared.state().drag.as_mut() {
                    drag.entered = true;
                }
                self.send(EmbedderMessage::DragEnter {
                    view,
                    serial: drag.serial,
                    x: at.x,
                    y: at.y,
                    mimes: Vec::new(),
                    actions: drag.actions,
                    own: true,
                });
                true
            }
            Event::PointerMoved(_) => {
                let Some(offer) = drag.offer.clone() else {
                    return true;
                };
                if state.pressed.is_empty() {
                    return true;
                }
                let scale = shared.state().desired.scale as f32;
                let icon = drag.icon.clone();
                let (size, hotspot) =
                    icon.as_ref()
                        .map_or((Size::new(1.0, 1.0), Point::ZERO), |icon| {
                            (
                                Size::new(
                                    icon.image.width as f32 / scale,
                                    icon.image.height as f32 / scale,
                                ),
                                Point::new(
                                    icon.image.hotspot_x as f32 / scale,
                                    icon.image.hotspot_y as f32 / scale,
                                ),
                            )
                        });
                let ghost =
                    DragIcon::new(size, hotspot, ctx.theme().clone(), move || match &icon {
                        Some(icon) => Element::new(FeedImage::new(icon.feed.clone())),
                        None => Element::empty(),
                    });
                ctx.start_drag(DragStart::new(offer, ghost).actions(drag_actions(drag.actions)));
                state.dragging_out = true;
                state.pressed.clear();
                self.send(EmbedderMessage::DragLeave { view });
                true
            }
            Event::PointerReleased {
                position, button, ..
            } => {
                state.pressed.retain(|pressed| pressed != button);
                if state.pressed.is_empty() && !state.locked {
                    ctx.release_pointer();
                }
                let at = local(*position);
                self.send(EmbedderMessage::DragDrop {
                    view,
                    x: at.x,
                    y: at.y,
                });
                true
            }
            _ => false,
        }
    }

    fn end_outgoing(&self, end: DragEnd) {
        let shared = self.view.shared();
        let Some(serial) = shared.state().drag.as_ref().map(|drag| drag.serial) else {
            return;
        };
        let action = match end {
            DragEnd::Landed(DragAction::Move) => WireAction::Move,
            DragEnd::Landed(DragAction::Copy | DragAction::Ask) => WireAction::Copy,
            DragEnd::Nowhere | DragEnd::Aborted => WireAction::Declined,
        };
        self.send(EmbedderMessage::DragEnded { serial, action });
    }

    fn draw_content(&self, shared: &ViewShared, content: Content, ctx: &mut PaintCtx<'_>) {
        let (source, width, height) = match content {
            Content::Empty => return,
            Content::Imported { width, height } => (
                ImageSource::Imported(shared.imported.clone()),
                width,
                height,
            ),
            Content::Feed { width, height } => {
                (ImageSource::Feed(shared.feed.clone()), width, height)
            }
        };
        let bounds = ctx.bounds();
        let scale = ctx.scale();
        ctx.draw_sprite(Sprite::new(
            Rect::new(
                bounds.origin.x,
                bounds.origin.y,
                width as f32 / scale,
                height as f32 / scale,
            ),
            source,
        ));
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
            | Behavior::CATCHES_DROPS
            | Behavior::CLIPS
    }

    fn paint(&self, state: &mut WebSurfaceState, ctx: &mut PaintCtx<'_>) {
        self.follow_view(state);
        self.release_focus(state);
        let bounds = ctx.bounds();
        if bounds.is_empty() {
            return;
        }
        let shared = Arc::clone(self.view.shared());
        if !state.watching {
            let handle = ctx.handle();
            shared.watch(Box::new(move || handle.repaint()));
            state.watching = true;
        }
        self.view.resize(bounds.size, f64::from(ctx.scale()));
        ctx.pulse(shared.pulse());
        let (content, cursor) = {
            let view = shared.state();
            (view.content, view.cursor.clone())
        };
        let pointer = state.pointer;
        ctx.clipped(bounds, |ctx| {
            self.draw_content(&shared, content, ctx);
            if let (Cursor::Image { feed, image }, Some(pointer)) = (&cursor, pointer) {
                let scale = ctx.scale();
                ctx.draw_sprite(Sprite::new(
                    Rect::new(
                        bounds.origin.x + pointer.x - image.hotspot_x as f32 / scale,
                        bounds.origin.y + pointer.y - image.hotspot_y as f32 / scale,
                        image.width as f32 / scale,
                        image.height as f32 / scale,
                    ),
                    ImageSource::Feed(feed.clone()),
                ));
            }
        });
    }

    fn event(&self, state: &mut WebSurfaceState, event: &Event, ctx: &mut EventCtx<'_>) {
        self.follow_view(state);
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
        self.follow_lock(state, ctx);
        let handled = self.engine_drag(state, event, ctx) || self.deliver(state, event, ctx);
        if !handled {
            return;
        }
        if matches!(self.view.shared().state().cursor, Cursor::Image { .. }) {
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
        Some(match self.view.shared().state().cursor {
            Cursor::Named(shape) => shape,
            Cursor::Image { .. } => CursorShape::Hidden,
        })
    }

    fn caret(&self, _state: &WebSurfaceState) -> Option<Rect> {
        let shared = self.view.shared();
        let view = shared.state();
        view.text_input?;
        let scale = view.desired.scale as f32;
        Some(match view.caret {
            Some(caret) => Rect::new(
                caret.x as f32 / scale,
                caret.y as f32 / scale,
                (caret.width as f32 / scale).max(1.0),
                (caret.height as f32 / scale).max(1.0),
            ),
            None => Rect::new(0.0, 0.0, 1.0, 1.0),
        })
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

fn wire_button(button: PointerButton) -> Option<Button> {
    match button {
        PointerButton::Primary => Some(Button::Primary),
        PointerButton::Middle => Some(Button::Middle),
        PointerButton::Secondary => Some(Button::Secondary),
        PointerButton::Back | PointerButton::Forward | PointerButton::Other(_) => None,
    }
}

fn wire_phase(phase: GesturePhase) -> Phase {
    match phase {
        GesturePhase::Began => Phase::Began,
        GesturePhase::Moved => Phase::Moved,
        GesturePhase::Ended => Phase::Ended,
        GesturePhase::Cancelled => Phase::Cancelled,
    }
}

fn modifier_bits(modifiers: Modifiers) -> WireModifiers {
    let mut bits = WireModifiers::empty();
    bits.set(WireModifiers::SHIFT, modifiers.shift);
    bits.set(WireModifiers::CONTROL, modifiers.control);
    bits.set(WireModifiers::ALT, modifiers.alt);
    bits.set(WireModifiers::LOGO, modifiers.logo);
    bits
}

fn action_bits(actions: DragActions) -> WireActions {
    let mut bits = WireActions::empty();
    bits.set(WireActions::COPY, actions.contains(DragAction::Copy));
    bits.set(WireActions::MOVE, actions.contains(DragAction::Move));
    bits
}

fn drag_actions(bits: WireActions) -> DragActions {
    let copy = bits.intersects(WireActions::COPY | WireActions::LINK);
    match (copy, bits.contains(WireActions::MOVE)) {
        (true, true) => DragActions::COPY_OR_MOVE,
        (false, true) => DragActions::MOVE,
        _ => DragActions::COPY,
    }
}

fn dom_key(key: Key) -> String {
    let named = match key {
        Key::Char(character) => return character.to_string(),
        Key::Space => return " ".to_owned(),
        Key::F(number) => return format!("F{number}"),
        Key::Enter => "Enter",
        Key::Escape => "Escape",
        Key::Tab => "Tab",
        Key::Backspace => "Backspace",
        Key::Delete => "Delete",
        Key::Insert => "Insert",
        Key::ArrowUp => "ArrowUp",
        Key::ArrowDown => "ArrowDown",
        Key::ArrowLeft => "ArrowLeft",
        Key::ArrowRight => "ArrowRight",
        Key::Home => "Home",
        Key::End => "End",
        Key::PageUp => "PageUp",
        Key::PageDown => "PageDown",
        Key::PrintScreen => "PrintScreen",
        Key::Menu => "ContextMenu",
        Key::BrowserBack => "BrowserBack",
        Key::BrowserForward => "BrowserForward",
        Key::BrowserRefresh => "BrowserRefresh",
        Key::BrowserHome => "BrowserHome",
        Key::Copy => "Copy",
        Key::Cut => "Cut",
        Key::Paste => "Paste",
        Key::Undo => "Undo",
        Key::Redo => "Redo",
        Key::Find => "Find",
        Key::AudioVolumeUp => "AudioVolumeUp",
        Key::AudioVolumeDown => "AudioVolumeDown",
        Key::AudioVolumeMute => "AudioVolumeMute",
        Key::MicrophoneVolumeMute => "MicrophoneVolumeMute",
        Key::MediaPlayPause => "MediaPlayPause",
        Key::MediaPause => "MediaPause",
        Key::MediaStop => "MediaStop",
        Key::MediaTrackNext => "MediaTrackNext",
        Key::MediaTrackPrevious => "MediaTrackPrevious",
        Key::MediaFastForward => "MediaFastForward",
        Key::MediaRewind => "MediaRewind",
        Key::BrightnessUp => "BrightnessUp",
        Key::BrightnessDown => "BrightnessDown",
        Key::KeyboardBrightnessUp | Key::KeyboardBrightnessDown | Key::KeyboardBrightnessToggle => {
            "Unidentified"
        }
        Key::Convert => "Convert",
        Key::NonConvert => "NonConvert",
        Key::ZenkakuHankaku => "ZenkakuHankaku",
        Key::KanaMode => "KanaMode",
        Key::Eisu => "Eisu",
        Key::HangulMode => "HangulMode",
        Key::HanjaMode => "HanjaMode",
        Key::ShiftLeft | Key::ShiftRight => "Shift",
        Key::ControlLeft | Key::ControlRight => "Control",
        Key::AltLeft | Key::AltRight => "Alt",
        Key::MetaLeft | Key::MetaRight => "Meta",
        Key::Unidentified => "Unidentified",
    };
    named.to_owned()
}
