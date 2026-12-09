use animator_sound::{Attenuation, SoundSetting};
use animator_ui::{centred, disc, dotted};
use rikka_app::prelude::*;
use rikka_ui::motion;

const REACH_SHOWN: f32 = 32.0;
const INSET: f32 = 6.0;
const RIM: f32 = 1.0;
const SOURCE: f32 = 5.0;
const SOURCE_HELD: f32 = 7.0;
const LISTENER: f32 = 4.0;
const CAPTION: f32 = 10.0;
const CAPTION_LINE: f32 = 12.0;
const LARGE: f32 = 120.0;

pub type Levels = Vec<(SoundSetting, f32)>;

fn reach(attenuation: &Attenuation) -> f32 {
    attenuation
        .maximum_distance()
        .min(REACH_SHOWN)
        .max(attenuation.reference_distance() * 2.0)
}

fn share_of(distance: f32, reach: f32) -> f32 {
    (distance.max(0.0) / reach).sqrt().min(1.0)
}

fn distance_of(share: f32, reach: f32) -> f32 {
    share.clamp(0.0, 1.0).powi(2) * reach
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Shape {
    Fan { pan: f32, distance: f32 },
    Radar { x: f32, z: f32 },
}

pub struct Pad {
    shape: Shape,
    attenuation: Attenuation,
    caption: Option<Label>,
    on_draft: Handler<(Levels,)>,
    on_apply: Handler<(Levels,)>,
}

#[derive(Debug, Default)]
pub struct PadState {
    held: Option<Shape>,
}

impl Pad {
    pub fn fan<Drafted, Applied>(
        pan: f32,
        distance: f32,
        attenuation: Attenuation,
        on_draft: impl IntoHandler<(Levels,), (), Drafted>,
        on_apply: impl IntoHandler<(Levels,), (), Applied>,
    ) -> Self {
        Self {
            shape: Shape::Fan { pan, distance },
            attenuation,
            caption: None,
            on_draft: on_draft.into_handler(),
            on_apply: on_apply.into_handler(),
        }
    }

    pub fn radar<Drafted, Applied>(
        x: f32,
        z: f32,
        attenuation: Attenuation,
        on_draft: impl IntoHandler<(Levels,), (), Drafted>,
        on_apply: impl IntoHandler<(Levels,), (), Applied>,
    ) -> Self {
        Self {
            shape: Shape::Radar { x, z },
            attenuation,
            caption: None,
            on_draft: on_draft.into_handler(),
            on_apply: on_apply.into_handler(),
        }
    }

    #[must_use]
    pub fn caption(mut self, caption: Label) -> Self {
        self.caption = Some(caption);
        self
    }

    fn centre(&self, bounds: Rect) -> (Point, f32) {
        match self.shape {
            Shape::Fan { .. } => {
                let radius = (bounds.width() / 2.0).min(bounds.height()) - INSET;
                (
                    Point::new(bounds.center().x, bounds.max_y() - INSET),
                    radius.max(1.0),
                )
            }
            Shape::Radar { .. } => (
                bounds.center(),
                (bounds.width().min(bounds.height()) / 2.0 - INSET).max(1.0),
            ),
        }
    }

    fn spot(&self, bounds: Rect, shape: Shape) -> Point {
        let (centre, radius) = self.centre(bounds);
        let reach = reach(&self.attenuation);
        match shape {
            Shape::Fan { pan, distance } => {
                let angle = pan.clamp(-1.0, 1.0) * std::f32::consts::FRAC_PI_2;
                let along = share_of(distance, reach) * radius;
                Point::new(
                    centre.x + angle.sin() * along,
                    centre.y - angle.cos() * along,
                )
            }
            Shape::Radar { x, z } => {
                let distance = x.hypot(z);
                let along = share_of(distance, reach) * radius;
                let (across, down) = match distance > f32::EPSILON {
                    true => (x / distance, z / distance),
                    false => (0.0, 0.0),
                };
                Point::new(centre.x + across * along, centre.y + down * along)
            }
        }
    }

    fn shape_at(&self, bounds: Rect, at: Point) -> Shape {
        let (centre, radius) = self.centre(bounds);
        let reach = reach(&self.attenuation);
        let (dx, dy) = (at.x - centre.x, at.y - centre.y);
        let share = (dx.hypot(dy) / radius).min(1.0);
        match self.shape {
            Shape::Fan { .. } => {
                let quarter = std::f32::consts::FRAC_PI_2;
                let pan = dx.atan2(-dy).clamp(-quarter, quarter) / quarter;
                Shape::Fan {
                    pan,
                    distance: distance_of(share, reach),
                }
            }
            Shape::Radar { .. } => {
                let distance = distance_of(share, reach);
                let length = dx.hypot(dy);
                let (across, down) = match length > f32::EPSILON {
                    true => (dx / length, dy / length),
                    false => (0.0, 0.0),
                };
                Shape::Radar {
                    x: across * distance,
                    z: down * distance,
                }
            }
        }
    }

    fn levels(shape: Shape) -> Levels {
        match shape {
            Shape::Fan { pan, distance } => {
                vec![(SoundSetting::Pan, pan), (SoundSetting::Distance, distance)]
            }
            Shape::Radar { x, z } => vec![(SoundSetting::X, x), (SoundSetting::Z, z)],
        }
    }

    fn rest(&self) -> Shape {
        match self.shape {
            Shape::Fan { .. } => Shape::Fan {
                pan: 0.0,
                distance: self.attenuation.reference_distance(),
            },
            Shape::Radar { .. } => Shape::Radar { x: 0.0, z: 0.0 },
        }
    }
}

impl Widget for Pad {
    type State = PadState;

    fn paint(&self, state: &mut PadState, ctx: &mut PaintCtx<'_>) {
        let palette = palette();
        let bounds = ctx.bounds();
        let (centre, radius) = self.centre(bounds);
        let reach = reach(&self.attenuation);
        let large = bounds.width() >= LARGE;
        let fill = palette.surface_variant;
        match self.shape {
            Shape::Fan { .. } => {
                let upper = Rect::new(centre.x - radius, centre.y - radius, radius * 2.0, radius);
                ctx.clipped(upper, |ctx| {
                    ctx.draw_quad(disc(centre, radius).fill(fill).stroke(RIM, palette.outline));
                });
                ctx.draw_segment(
                    Point::new(centre.x - radius, centre.y),
                    Point::new(centre.x + radius, centre.y),
                    RIM,
                    palette.outline,
                );
                dotted(
                    ctx,
                    centre,
                    Point::new(centre.x, centre.y - radius),
                    palette.outline,
                );
            }
            Shape::Radar { .. } => {
                ctx.draw_quad(disc(centre, radius).fill(fill).stroke(RIM, palette.outline));
                dotted(
                    ctx,
                    Point::new(centre.x - radius, centre.y),
                    Point::new(centre.x + radius, centre.y),
                    palette.outline,
                );
                dotted(
                    ctx,
                    Point::new(centre.x, centre.y - radius),
                    Point::new(centre.x, centre.y + radius),
                    palette.outline,
                );
            }
        }
        for distance in [
            self.attenuation.reference_distance(),
            self.attenuation.maximum_distance(),
        ] {
            if distance > reach {
                continue;
            }
            let ring = share_of(distance, reach) * radius;
            let ring = ctx.animate_curve(("ring", distance.to_bits()), ring, motion::MORPH);
            let area = match self.shape {
                Shape::Fan { .. } => Rect::new(centre.x - ring, centre.y - ring, ring * 2.0, ring),
                Shape::Radar { .. } => Rect::from_circle(centre, ring),
            };
            ctx.clipped(area, |ctx| {
                ctx.draw_quad(disc(centre, ring).stroke(RIM, palette.accent.scale_alpha(0.5)));
            });
        }
        ctx.draw_quad(disc(centre, LISTENER).fill(palette.text_muted));
        if large && let Some(caption) = &self.caption {
            let line = Rect::new(bounds.x(), bounds.y(), bounds.width(), CAPTION_LINE);
            centred(
                ctx,
                line,
                TextRun::new(caption.to_string(), CAPTION),
                CAPTION_LINE,
                palette.text_muted,
            );
        }
        let held = state.held.is_some();
        let at = self.spot(bounds, state.held.unwrap_or(self.shape));
        let size = ctx.animate_curve(
            "source",
            match held {
                true => SOURCE_HELD,
                false => SOURCE,
            },
            motion::MORPH,
        );
        let colour = ctx.animate_curve(
            "source-tint",
            match held {
                true => palette.warning,
                false => palette.accent,
            },
            motion::COLOR,
        );
        ctx.draw_segment(centre, at, RIM, colour.scale_alpha(0.5));
        ctx.draw_quad(
            disc(at, size)
                .fill(colour)
                .stroke(RIM, Color::WHITE.scale_alpha(0.8)),
        );
    }

    fn event(&self, state: &mut PadState, event: &Event, ctx: &mut EventCtx<'_>) {
        let bounds = ctx.bounds();
        match *event {
            Event::PointerPressed {
                position,
                button: PointerButton::Primary,
                ..
            } => {
                ctx.keep_focus();
                if ctx.presses() >= 2 {
                    state.held = None;
                    ctx.request_paint();
                    ctx.call(&self.on_apply, (Self::levels(self.rest()),));
                    return;
                }
                let shape = self.shape_at(bounds, position);
                state.held = Some(shape);
                ctx.capture_pointer();
                ctx.request_paint();
                ctx.call(&self.on_draft, (Self::levels(shape),));
            }
            Event::PointerMoved(position) if state.held.is_some() => {
                let shape = self.shape_at(bounds, position);
                state.held = Some(shape);
                ctx.request_paint();
                ctx.call(&self.on_draft, (Self::levels(shape),));
            }
            Event::PointerReleased { .. } => {
                if let Some(shape) = state.held.take() {
                    ctx.release_pointer();
                    ctx.request_paint();
                    ctx.call(&self.on_apply, (Self::levels(shape),));
                }
            }
            Event::PointerCancelled => {
                state.held = None;
                ctx.request_paint();
            }
            _ => {}
        }
    }

    fn same(&self, other: &Self) -> bool {
        self.shape == other.shape
            && self.attenuation == other.attenuation
            && self.caption == other.caption
    }

    fn debug_name(&self) -> &'static str {
        "SoundPad"
    }
}

impl std::fmt::Debug for Pad {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pad")
            .field("shape", &self.shape)
            .finish_non_exhaustive()
    }
}
