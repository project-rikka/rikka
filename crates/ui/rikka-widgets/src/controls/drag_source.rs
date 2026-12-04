use std::rc::Rc;

use rikka_theme::Theme;
use rikka_types::{Point, PointerButton};
use rikka_ui::{
    Action, Behavior, DRAG_SLOP, DragEnd, DragStart, Element, Event, EventCtx, IntoHandler, Layout,
    Style, Styled, View, Widget,
};

use crate::controls::grab::{Grab, GrabStep};

type Lift = Rc<dyn Fn(&Theme, Point) -> Option<DragStart>>;

#[must_use]
pub struct DragSource {
    child: Option<Element>,
    lift: Lift,
    press: Action,
    lifted: Action,
    ended: Action<(DragEnd,)>,
    enabled: bool,
    style: Style,
}

pub fn drag_source(
    child: impl View,
    lift: impl Fn(&Theme, Point) -> Option<DragStart> + 'static,
) -> DragSource {
    DragSource {
        child: Some(child.build()),
        lift: Rc::new(lift),
        press: Action::default(),
        lifted: Action::default(),
        ended: Action::default(),
        enabled: true,
        style: Style::default(),
    }
}

impl DragSource {
    pub fn on_press<Marker>(mut self, press: impl IntoHandler<(), (), Marker>) -> Self {
        self.press = Action::new(press);
        self
    }

    pub fn on_lift<Marker>(mut self, lifted: impl IntoHandler<(), (), Marker>) -> Self {
        self.lifted = Action::new(lifted);
        self
    }

    pub fn on_end<Marker>(mut self, ended: impl IntoHandler<(DragEnd,), (), Marker>) -> Self {
        self.ended = Action::new(ended);
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    fn lift(&self, held: Point, ctx: &mut EventCtx<'_>) {
        let grip = held - ctx.bounds().origin;
        let Some(drag) = (self.lift)(ctx.theme(), grip) else {
            return;
        };
        ctx.act(&self.lifted, ());
        ctx.start_drag(drag);
        ctx.set_handled();
    }
}

#[derive(Debug, Default)]
#[doc(hidden)]
pub struct DragSourceState {
    grab: Grab<Point>,
}

impl Widget for DragSource {
    type State = DragSourceState;

    fn layout(&self) -> Layout {
        Layout::column().with(&self.style)
    }

    fn event(&self, state: &mut DragSourceState, event: &Event, ctx: &mut EventCtx<'_>) {
        if let Some(step) = state.grab.update(event, ctx) {
            match step {
                GrabStep::Moved { held, to } if to.distance(held) > DRAG_SLOP => {
                    state.grab.end(ctx);
                    self.lift(held, ctx);
                }
                GrabStep::Ended { at, .. } if ctx.bounds().contains(at) => {
                    ctx.act(&self.press, ());
                }
                GrabStep::Moved { .. } | GrabStep::Ended { .. } | GrabStep::Cancelled { .. } => {}
            }
            return;
        }
        match *event {
            Event::PointerPressed {
                button: PointerButton::Primary,
                position,
                ..
            } if self.enabled && ctx.bounds().contains(position) => {
                state.grab.begin(position, ctx);
            }
            Event::DragEnded(end) => ctx.act(&self.ended, (end,)),
            _ => {}
        }
    }

    fn behavior(&self, _state: &DragSourceState) -> Behavior {
        Behavior::TRACKS_HOVER
    }

    fn same(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.lift, &other.lift)
            && self.press == other.press
            && self.lifted == other.lifted
            && self.ended == other.ended
            && self.enabled == other.enabled
            && self.style == other.style
    }
}

impl std::fmt::Debug for DragSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DragSource")
            .field("enabled", &self.enabled)
            .finish_non_exhaustive()
    }
}

impl View for DragSource {
    fn build(mut self) -> Element {
        let children = self.child.take().into_iter().collect();
        Element::with_children(self, children)
    }
}

impl Styled for DragSource {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}
