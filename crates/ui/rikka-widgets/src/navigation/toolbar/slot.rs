use rikka_types::{Point, Rect};
use rikka_ui::{Align, Behavior, Inset, Layout, Length, PaintCtx, Quad, Widget, motion};

const HAIRLINE: f32 = 1.0;
const DIVIDER_HEIGHT: f32 = 20.0;
const ARRIVAL: &str = "arrival";

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Placement {
    Fixed { divider: Option<f32> },
    Flexible { least: f32 },
    Offstage { x: f32 },
}

#[derive(Debug, PartialEq)]
pub(super) struct Slot {
    pub(super) placement: Placement,
    pub(super) arriving: bool,
}

#[derive(Debug, Default)]
pub(super) struct SlotState {
    painted: bool,
}

pub(super) fn divider_space(gap: f32) -> f32 {
    gap + HAIRLINE
}

impl Slot {
    fn arrive(&self, state: &mut SlotState, ctx: &mut PaintCtx<'_>) {
        if !std::mem::replace(&mut state.painted, true) {
            ctx.jump(ARRIVAL, f32::from(u8::from(!self.arriving)));
        }
        let shown = ctx.progress(ARRIVAL, true, motion::POP, motion::POP_OUT);
        if shown < 1.0 {
            ctx.pop_subtree(shown, ctx.bounds().center());
        }
    }
}

impl Widget for Slot {
    type State = SlotState;

    fn layout(&self) -> Layout {
        let layout = Layout::row().align_items(Align::Center);
        match self.placement {
            Placement::Fixed { divider } => {
                layout
                    .fixed()
                    .padding(Inset::exact(0.0, 0.0, 0.0, divider.unwrap_or_default()))
            }
            Placement::Flexible { least } => {
                layout.grow(1.0).shrink(1.0).min_width(Length::px(least))
            }
            Placement::Offstage { x } => layout.fixed().placed_at(Point::new(x, 0.0)),
        }
    }

    fn paint(&self, state: &mut SlotState, ctx: &mut PaintCtx<'_>) {
        self.arrive(state, ctx);
        let Placement::Fixed { divider: Some(_) } = self.placement else {
            return;
        };
        let bounds = ctx.bounds();
        let line = Rect::new(
            bounds.x(),
            bounds.center().y - DIVIDER_HEIGHT / 2.0,
            HAIRLINE,
            DIVIDER_HEIGHT,
        );
        let outline = ctx.theme().palette().outline;
        ctx.draw_quad(Quad::new(line).fill(outline));
    }

    fn behavior(&self, _state: &SlotState) -> Behavior {
        match self.placement {
            Placement::Offstage { .. } => Behavior::INERT,
            Placement::Fixed { .. } | Placement::Flexible { .. } => Behavior::NONE,
        }
    }

    fn same(&self, other: &Self) -> bool {
        self == other
    }
}
