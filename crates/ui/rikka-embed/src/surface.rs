use std::sync::Arc;

use rikka_compositor_types::OutputScale;
use rikka_input::evdev::button_code;
use rikka_types::{CursorShape, Point, PointerButton, Rect, SCROLL_LINE, TextTarget};
use rikka_ui::{
    Behavior, Event, EventCtx, Layout, PaintCtx, ScrollPhase, ScrollSource, Sprite, Style, Widget,
};

use crate::embed::Embed;
use crate::order::{Order, Pane, PointerOrder, Scroll};
use crate::shared::{Cursor, Layer};

type Observer = Arc<dyn Fn(&Event) + Send + Sync>;

/// The windows of an [`Embed`], filling the room the view gives them.
#[must_use]
#[derive(rikka_ui::Widget)]
pub struct EmbedSurface {
    embed: Embed,
    observer: Option<Observer>,
    #[style]
    style: Style,
}

#[derive(Debug, Default)]
pub struct EmbedState {
    embed: Option<Embed>,
    watching: bool,
    pressed: Vec<PointerButton>,
    pointer: Option<Point>,
    locked: bool,
}

pub fn embed_view(embed: &Embed) -> EmbedSurface {
    EmbedSurface {
        embed: embed.clone(),
        observer: None,
        style: Style::default(),
    }
}

impl EmbedSurface {
    /// Tells `observer` every event the windows are given.
    pub fn observe_input(
        mut self,
        observer: impl Fn(&Event) + Send + Sync + 'static,
    ) -> EmbedSurface {
        self.observer = Some(Arc::new(observer));
        self
    }

    fn follow(&self, state: &mut EmbedState) {
        if state.embed.as_ref() != Some(&self.embed) {
            *state = EmbedState {
                embed: Some(self.embed.clone()),
                ..EmbedState::default()
            };
        }
    }

    fn follow_lock(&self, state: &mut EmbedState, ctx: &mut EventCtx<'_>) {
        let locked = self.embed.shared().looks().locked;
        if locked && !state.locked {
            ctx.lock_pointer();
        } else if !locked && state.locked {
            ctx.release_pointer();
        }
        state.locked = locked;
    }

    fn pointed(
        state: &mut EmbedState,
        event: &Event,
        ctx: &mut EventCtx<'_>,
    ) -> Option<Vec<PointerOrder>> {
        let origin = ctx.bounds().origin;
        let mut moved = |at: Point| {
            state.pointer = Some(at - origin);
            PointerOrder::Moved(at - origin)
        };
        Some(match event {
            Event::PointerMoved(at) => vec![moved(*at)],
            Event::PointerTravelled(by) if state.locked => vec![PointerOrder::Travelled(*by)],
            Event::PointerPressed {
                position, button, ..
            } => {
                let at = moved(*position);
                ctx.capture_pointer();
                if !state.pressed.contains(button) {
                    state.pressed.push(*button);
                }
                vec![at, PointerOrder::Pressed(button_code(*button))]
            }
            Event::PointerReleased {
                position, button, ..
            } => {
                let at = moved(*position);
                state.pressed.retain(|pressed| pressed != button);
                if state.pressed.is_empty() && !state.locked {
                    ctx.release_pointer();
                }
                vec![at, PointerOrder::Released(button_code(*button))]
            }
            Event::PointerCancelled => std::mem::take(&mut state.pressed)
                .into_iter()
                .map(|button| PointerOrder::Released(button_code(button)))
                .collect(),
            Event::PointerLeft | Event::PointerExited => {
                state.pointer = None;
                vec![PointerOrder::Left]
            }
            Event::Scroll {
                position,
                delta,
                source,
                ..
            } => {
                let at = moved(*position);
                let offset = delta.offset();
                let scroll = match source {
                    ScrollSource::Continuous(ScrollPhase::Ended) => Scroll::Rest,
                    ScrollSource::Continuous(_) => Scroll::Glide(offset),
                    _ => {
                        Scroll::Notches(Point::new(offset.x / SCROLL_LINE, offset.y / SCROLL_LINE))
                    }
                };
                vec![at, PointerOrder::Scrolled(scroll)]
            }
            Event::Gesture { position, gesture } => {
                vec![moved(*position), PointerOrder::Gestured(*gesture)]
            }
            _ => return None,
        })
    }
}

fn typed(event: &Event) -> Option<Order> {
    Some(match event {
        Event::FocusGained => Order::Focused(true),
        Event::FocusLost => Order::Focused(false),
        Event::KeyPressed { code, .. } => Order::Key {
            code: code.evdev(),
            pressed: true,
        },
        Event::KeyReleased { code, .. } => Order::Key {
            code: code.evdev(),
            pressed: false,
        },
        Event::Preedit { text, cursor } => Order::Preedit {
            text: text.clone(),
            cursor: cursor.clone(),
        },
        Event::Commit(text) => Order::Commit(text.clone()),
        _ => return None,
    })
}

fn draw(layer: &Layer, by: Point, ctx: &mut PaintCtx<'_>) {
    let moved = |rect: Rect| {
        let (left, top) = (ctx.snap(rect.min_x()), ctx.snap(rect.min_y()));
        let (right, bottom) = (ctx.snap(rect.max_x()), ctx.snap(rect.max_y()));
        Rect::new(by.x + left, by.y + top, right - left, bottom - top)
    };
    let (shown, whole) = (moved(layer.shown), moved(layer.whole));
    ctx.clipped(shown, |ctx| {
        ctx.with_opacity(layer.alpha, |ctx| {
            ctx.draw_sprite(Sprite::new(whole, layer.pixels.clone()));
        });
    });
}

impl Widget for EmbedSurface {
    type State = EmbedState;

    fn layout(&self) -> Layout {
        Layout::DEFAULT.with(&self.style)
    }

    fn behavior(&self, _state: &EmbedState) -> Behavior {
        Behavior::FOCUSABLE
            | Behavior::TAKES_TAB
            | Behavior::TAKES_FOCUS
            | Behavior::TRACKS_HOVER
            | Behavior::TRACKS_PLACE
            | Behavior::CLIPS
    }

    fn paint(&self, state: &mut EmbedState, ctx: &mut PaintCtx<'_>) {
        self.follow(state);
        let bounds = ctx.bounds();
        if bounds.is_empty() {
            return;
        }
        let shared = Arc::clone(self.embed.shared());
        if !state.watching {
            let handle = ctx.handle();
            shared.paint_with(move || handle.repaint());
            state.watching = true;
        }
        shared.place(Pane {
            width: (bounds.width().round() as i32).max(1),
            height: (bounds.height().round() as i32).max(1),
            scale: OutputScale::nearest(f64::from(ctx.scale())),
        });
        ctx.pulse(shared.pulse());
        let (layers, cursor) = {
            let looks = shared.looks();
            (looks.layers.clone(), looks.cursor.clone())
        };
        let origin = ctx.snap_rect(bounds).origin;
        ctx.clipped(bounds, |ctx| {
            for layer in &layers {
                draw(layer, origin, ctx);
            }
            if let (Cursor::Drawn { layer, hotspot }, Some(at)) = (&cursor, state.pointer) {
                let at = at - *hotspot;
                draw(
                    layer,
                    origin + Point::new(ctx.snap(at.x), ctx.snap(at.y)),
                    ctx,
                );
            }
        });
    }

    fn event(&self, state: &mut EmbedState, event: &Event, ctx: &mut EventCtx<'_>) {
        self.follow(state);
        self.follow_lock(state, ctx);
        let shared = self.embed.shared();
        if let Some(orders) = EmbedSurface::pointed(state, event, ctx) {
            for order in orders {
                shared.order(Order::Pointer(order));
            }
            if matches!(shared.looks().cursor, Cursor::Drawn { .. }) {
                ctx.request_paint();
            }
        } else if let Some(order) = typed(event) {
            shared.order(order);
        } else {
            return;
        }
        if let Some(observer) = &self.observer {
            observer(event);
        }
        ctx.set_handled();
    }

    fn cursor(&self, _state: &EmbedState, _bounds: Rect, _point: Point) -> Option<CursorShape> {
        Some(match self.embed.shared().looks().cursor {
            Cursor::Shape(shape) => shape,
            Cursor::Drawn { .. } => CursorShape::Hidden,
        })
    }

    fn text_target(&self, _state: &EmbedState) -> Option<TextTarget> {
        self.embed.shared().looks().text
    }
}
