use std::hash::{DefaultHasher, Hash, Hasher};

use rikka_app::prelude::*;
use rikka_ui::{Element, Handler, Layout};

pub fn mark_of(subject: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    subject.hash(&mut hasher);
    hasher.finish()
}

pub fn context_area(body: impl View, open: Handler<(Anchor,)>) -> Element {
    context_request(body, open.map(|(at,): (Point,)| (Anchor::at(at),)))
        .fill_width()
        .build()
}

pub fn context_row(aim: Handler<(Modifiers,)>, body: impl View) -> Element {
    Element::with_children(ContextRow { aim }, vec![body.build()])
}

struct ContextRow {
    aim: Handler<(Modifiers,)>,
}

impl Widget for ContextRow {
    type State = ();

    fn layout(&self) -> Layout {
        Layout::column()
    }

    fn event(&self, (): &mut (), event: &Event, ctx: &mut EventCtx<'_>) {
        if let Event::PointerPressed {
            button: PointerButton::Secondary,
            modifiers,
            ..
        } = *event
        {
            ctx.call(&self.aim, (modifiers,));
        }
    }

    fn debug_name(&self) -> &'static str {
        "ContextRow"
    }
}

pub fn tap(body: impl View, press: Handler<(Modifiers,)>) -> Element {
    Element::with_children(Tap { press }, vec![body.build()])
}

struct Tap {
    press: Handler<(Modifiers,)>,
}

impl Widget for Tap {
    type State = ();

    fn layout(&self) -> Layout {
        Layout::column()
    }

    fn behavior(&self, (): &()) -> Behavior {
        Behavior::TRACKS_HOVER
    }

    fn paint(&self, (): &mut (), ctx: &mut PaintCtx<'_>) {
        if ctx.hovered() {
            let fill = ctx.theme().hover_layer();
            ctx.draw_quad(Quad::new(ctx.bounds()).fill(fill).radius(Corner::Item));
        }
    }

    fn event(&self, (): &mut (), event: &Event, ctx: &mut EventCtx<'_>) {
        match *event {
            Event::PointerEntered | Event::PointerExited => ctx.request_paint(),
            Event::PointerPressed {
                button: PointerButton::Primary,
                ..
            } => ctx.set_handled(),
            Event::PointerReleased {
                button: PointerButton::Primary,
                position,
                modifiers,
            } if ctx.bounds().contains(position) => {
                ctx.call(&self.press, (modifiers,));
                ctx.set_handled();
            }
            _ => {}
        }
    }

    fn cursor(&self, (): &(), _bounds: Rect, _point: Point) -> Option<CursorShape> {
        Some(CursorShape::Pointer)
    }
}
