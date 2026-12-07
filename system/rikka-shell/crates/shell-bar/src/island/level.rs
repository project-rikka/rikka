use rikka_types::{Point, PointerButton, Rect};
use rikka_ui::{
    Action, Axis, Behavior, Element, Event, EventCtx, IntoHandler, Layout, Length, PaintCtx, Quad,
    View, Widget, motion,
};
use rikka_widgets::{Grab, GrabStep};

use crate::axis;

pub(crate) const LENGTH: f32 = 96.0;

const REACH: f32 = 16.0;
const THICKNESS: f32 = 6.0;
const ENGAGED: f32 = 1.5;

const SHOWN: &str = "island.level";
const SWELL: &str = "island.level.swell";
const FILL: &str = "island.level.fill";

pub(crate) struct Level {
    fraction: f32,
    muted: bool,
    axis: Axis,
    on_change: Action<(f32,)>,
}

pub(crate) fn level(fraction: f32, axis: Axis) -> Level {
    Level {
        fraction: fraction.clamp(0.0, 1.0),
        muted: false,
        axis,
        on_change: Action::default(),
    }
}

impl Level {
    pub(crate) fn muted(mut self, muted: bool) -> Level {
        self.muted = muted;
        self
    }

    pub(crate) fn on_change<Marker>(
        mut self,
        on_change: impl IntoHandler<(f32,), (), Marker>,
    ) -> Level {
        self.on_change = Action::new(on_change);
        self
    }

    fn pointed(&self, bounds: Rect, at: Point) -> f32 {
        let fraction = match self.axis {
            Axis::Horizontal => (at.x - bounds.x()) / bounds.width(),
            Axis::Vertical => (bounds.y() + bounds.height() - at.y) / bounds.height(),
        };
        fraction.clamp(0.0, 1.0)
    }

    fn change(&self, ctx: &mut EventCtx<'_>, fraction: f32) {
        if fraction != self.fraction {
            ctx.act(&self.on_change, (fraction,));
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct LevelState {
    grab: Grab,
}

impl Widget for Level {
    type State = LevelState;

    fn layout(&self) -> Layout {
        axis::sized(
            axis::layout(self.axis),
            self.axis,
            Length::px(LENGTH),
            Length::px(REACH),
        )
        .fixed()
    }

    fn paint(&self, state: &mut LevelState, ctx: &mut PaintCtx<'_>) {
        let bounds = ctx.bounds();
        let palette = ctx.palette();
        let held = state.grab.is_held();
        let shown = ctx.steer(SHOWN, self.fraction, held).clamp(0.0, 1.0);
        let swell = ctx.animate_curve(SWELL, if held { ENGAGED } else { 1.0 }, motion::MORPH);
        let thickness = THICKNESS * swell;
        let (track, filled) = match self.axis {
            Axis::Horizontal => {
                let track = Rect::new(
                    bounds.x(),
                    bounds.center().y - thickness / 2.0,
                    bounds.width(),
                    thickness,
                );
                let filled = Rect::new(track.x(), track.y(), track.width() * shown, thickness);
                (track, filled)
            }
            Axis::Vertical => {
                let track = Rect::new(
                    bounds.center().x - thickness / 2.0,
                    bounds.y(),
                    thickness,
                    bounds.height(),
                );
                let length = track.height() * shown;
                let filled = Rect::new(
                    track.x(),
                    track.y() + track.height() - length,
                    thickness,
                    length,
                );
                (track, filled)
            }
        };
        let fill = ctx.fade(
            FILL,
            Some(match self.muted {
                true => palette.text_muted,
                false => palette.accent,
            }),
            motion::COLOR,
        );
        let radius = thickness / 2.0;
        ctx.draw_quad(
            Quad::new(track)
                .fill(palette.surface_variant)
                .radius(radius),
        );
        if let Some(fill) = fill
            && shown > 0.0
        {
            ctx.draw_quad(Quad::new(filled).fill(fill).radius(radius));
        }
    }

    fn event(&self, state: &mut LevelState, event: &Event, ctx: &mut EventCtx<'_>) {
        let bounds = ctx.bounds();
        match state.grab.update(event, ctx) {
            Some(GrabStep::Moved { to, .. }) => return self.change(ctx, self.pointed(bounds, to)),
            Some(GrabStep::Ended { at, .. }) => return self.change(ctx, self.pointed(bounds, at)),
            Some(GrabStep::Cancelled { .. }) => return,
            None => {}
        }
        if let Event::PointerPressed {
            button: PointerButton::Primary,
            position,
            ..
        } = event
        {
            state.grab.begin((), ctx);
            self.change(ctx, self.pointed(bounds, *position));
        }
    }

    fn behavior(&self, _state: &LevelState) -> Behavior {
        Behavior::TRACKS_HOVER
    }

    fn debug_name(&self) -> &'static str {
        "IslandLevel"
    }
}

impl std::fmt::Debug for Level {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Level")
            .field("fraction", &self.fraction)
            .field("muted", &self.muted)
            .finish_non_exhaustive()
    }
}

impl View for Level {
    fn build(self) -> Element {
        Element::new(self)
    }
}
