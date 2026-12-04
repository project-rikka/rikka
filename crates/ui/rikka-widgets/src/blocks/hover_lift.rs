use rikka_ui::{Behavior, Element, Layout, PaintCtx, Style, Styled, View, Widget, motion};

const RAISED: f32 = 1.03;

#[must_use]
pub struct HoverLift {
    child: Option<Element>,
    style: Style,
}

pub fn hover_lift(child: impl View) -> HoverLift {
    HoverLift {
        child: Some(child.build()),
        style: Style::default(),
    }
}

impl Widget for HoverLift {
    type State = ();

    fn layout(&self) -> Layout {
        Layout::column().with(&self.style)
    }

    fn paint(&self, (): &mut (), ctx: &mut PaintCtx<'_>) {
        let raised = ctx.animate_curve(
            "raised",
            if ctx.hovered() { RAISED } else { 1.0 },
            motion::HOVER,
        );
        ctx.set_subtree_scale(raised, ctx.bounds().center());
    }

    fn behavior(&self, (): &()) -> Behavior {
        Behavior::TRACKS_HOVER
    }

    fn same(&self, other: &Self) -> bool {
        self.style == other.style
    }
}

impl std::fmt::Debug for HoverLift {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HoverLift").finish_non_exhaustive()
    }
}

impl View for HoverLift {
    fn build(mut self) -> Element {
        let children = self.child.take().into_iter().collect();
        Element::with_children(self, children)
    }
}

impl Styled for HoverLift {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}
