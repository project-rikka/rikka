use rikka_types::{Point, Rect};
use rikka_ui::{Align, Behavior, Inset, Layout, Length, PaintCtx, Quad, Widget, motion};

const HAIRLINE: f32 = 1.0;
const DIVIDER_HEIGHT: f32 = 20.0;
const ARRIVAL: &str = "arrival";

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Placement {
    Fixed { lead: f32, rule: Option<f32> },
    Flexible { least: f32, lead: f32 },
    Offstage { x: f32 },
}

impl Placement {
    pub(super) fn lead(self) -> f32 {
        match self {
            Placement::Fixed { lead, .. } | Placement::Flexible { lead, .. } => lead,
            Placement::Offstage { .. } => 0.0,
        }
    }

    fn is_shown(self) -> bool {
        !matches!(self, Placement::Offstage { .. })
    }
}

#[derive(Debug, PartialEq)]
pub(super) struct Slot {
    pub(super) placement: Placement,
    pub(super) arriving: bool,
}

#[derive(Debug, Default)]
pub(super) struct SlotState {
    painted: bool,
    shown: bool,
}

pub(super) fn divider_space(gap: f32) -> f32 {
    gap + HAIRLINE
}

impl Slot {
    fn arrive(&self, state: &mut SlotState, ctx: &mut PaintCtx<'_>) {
        let shown = self.placement.is_shown();
        if !std::mem::replace(&mut state.painted, true) {
            ctx.jump(ARRIVAL, f32::from(u8::from(!self.arriving)));
        } else if shown && !state.shown {
            ctx.jump(ARRIVAL, 0.0);
        }
        state.shown = shown;
        let progress = ctx.progress(ARRIVAL, true, motion::POP, motion::POP_OUT);
        if progress < 1.0 {
            ctx.pop_subtree(progress, ctx.bounds().center());
        }
    }
}

impl Widget for Slot {
    type State = SlotState;

    fn layout(&self) -> Layout {
        let layout = Layout::row().align_items(Align::Center);
        let leading = |lead: f32| Inset::exact(0.0, 0.0, 0.0, lead);
        match self.placement {
            Placement::Fixed { lead, .. } => layout.fixed().padding(leading(lead)),
            Placement::Flexible { least, lead } => layout
                .grow(1.0)
                .shrink(1.0)
                .padding(leading(lead))
                .min_width(Length::px(least + lead)),
            Placement::Offstage { x } => layout.fixed().placed_at(Point::new(x, 0.0)),
        }
    }

    fn paint(&self, state: &mut SlotState, ctx: &mut PaintCtx<'_>) {
        self.arrive(state, ctx);
        let Placement::Fixed {
            rule: Some(offset), ..
        } = self.placement
        else {
            return;
        };
        let bounds = ctx.bounds();
        let line = Rect::new(
            bounds.x() + offset,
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
