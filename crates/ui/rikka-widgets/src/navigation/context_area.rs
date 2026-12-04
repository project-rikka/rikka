use rikka_types::{Point, PointerButton};
use rikka_ui::{
    Command, Element, Event, EventCtx, Handler, IntoHandler, Layout, PaintCtx, Style, Styled, View,
    Widget,
};

use crate::navigation::menu::{ContextMenu, MenuItem};

type Items = Box<dyn Fn() -> Vec<MenuItem>>;

enum Opens {
    Items(Items),
    Request(Handler<(Point,)>),
}

pub struct ContextArea {
    child: Option<Element>,
    opens: Opens,
    style: Style,
}

pub fn context_area(child: impl View, items: impl Fn() -> Vec<MenuItem> + 'static) -> ContextArea {
    ContextArea::new(child, Opens::Items(Box::new(items)))
}

pub fn context_request<Marker>(
    child: impl View,
    on_request: impl IntoHandler<(Point,), (), Marker>,
) -> ContextArea {
    ContextArea::new(child, Opens::Request(on_request.into_handler()))
}

impl ContextArea {
    fn new(child: impl View, opens: Opens) -> ContextArea {
        ContextArea {
            child: Some(child.build()),
            opens,
            style: Style::default(),
        }
    }

    fn open(&self, state: &mut ContextAreaState, at: Option<Point>, ctx: &mut EventCtx<'_>) {
        ctx.set_handled();
        match (&self.opens, at) {
            (Opens::Items(items), Some(at)) => state.menu.open(items(), at, ctx),
            (Opens::Items(items), None) => state.menu.open_by_keys(items(), None, ctx),
            (Opens::Request(on_request), at) => {
                ctx.keep_focus();
                ctx.call(on_request, (at.unwrap_or(ctx.bounds().origin),));
            }
        }
    }
}

#[derive(Debug, Default)]
pub struct ContextAreaState {
    menu: ContextMenu,
}

impl Widget for ContextArea {
    type State = ContextAreaState;

    fn layout(&self) -> Layout {
        Layout::column().with(&self.style)
    }

    fn paint(&self, state: &mut ContextAreaState, ctx: &mut PaintCtx<'_>) {
        state.menu.paint(ctx);
    }

    fn event(&self, state: &mut ContextAreaState, event: &Event, ctx: &mut EventCtx<'_>) {
        if state.menu.event(event, ctx) {
            return;
        }
        match *event {
            Event::PointerPressed {
                button: PointerButton::Secondary,
                position,
                ..
            } if ctx.bounds().contains(position) => self.open(state, Some(position), ctx),
            Event::Command(Command::ContextMenu) => self.open(state, None, ctx),
            _ => {}
        }
    }

    fn debug_name(&self) -> &'static str {
        "ContextArea"
    }
}

impl View for ContextArea {
    fn build(mut self) -> Element {
        let children = self.child.take().into_iter().collect();
        Element::with_children(self, children)
    }
}

impl Styled for ContextArea {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl std::fmt::Debug for ContextArea {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ContextArea").finish_non_exhaustive()
    }
}
