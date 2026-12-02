mod circle;

pub(crate) use circle::Circle;
use rikka_theme_wallpaper::Restyle;
use rikka_types::{Rect, RoundedRect};
use rikka_ui::{Curve, DurationToken, Easing, PaintCtx};

use crate::Picture;
use crate::media::Look;

pub const CROSSING: DurationToken = DurationToken::ExtraLong4;

pub const CROSSING_CURVE: Curve = Curve::Tween {
    easing: Easing::Standard,
    duration: CROSSING,
};

pub(crate) trait Transition: std::fmt::Debug + Send + Sync + 'static {
    fn duration(&self) -> DurationToken {
        CROSSING
    }

    fn curve(&self) -> Curve {
        Curve::Tween {
            easing: Easing::Standard,
            duration: self.duration(),
        }
    }

    fn paint(&self, progress: f32, stage: &mut Stage<'_, '_>);
}

type Shown<'a> = (&'a Picture, &'a mut Restyle);

#[derive(Debug)]
pub(crate) struct Stage<'a, 'ctx> {
    ctx: &'a mut PaintCtx<'ctx>,
    bounds: Rect,
    outgoing: Option<Shown<'a>>,
    incoming: Shown<'a>,
}

impl<'a, 'ctx> Stage<'a, 'ctx> {
    pub(crate) fn new(
        ctx: &'a mut PaintCtx<'ctx>,
        bounds: Rect,
        outgoing: Option<Shown<'a>>,
        incoming: Shown<'a>,
    ) -> Self {
        Self {
            ctx,
            bounds,
            outgoing,
            incoming,
        }
    }

    pub(crate) fn bounds(&self) -> Rect {
        self.bounds
    }

    pub(crate) fn outgoing(&mut self) -> Draw<'_, 'ctx> {
        let picture = self
            .outgoing
            .as_mut()
            .map(|(picture, restyle)| (*picture, &mut **restyle));
        Draw::new(self.ctx, self.bounds, picture, Look::Held)
    }

    pub(crate) fn incoming(&mut self) -> Draw<'_, 'ctx> {
        let (picture, restyle) = &mut self.incoming;
        Draw::new(
            self.ctx,
            self.bounds,
            Some((*picture, &mut **restyle)),
            Look::Following,
        )
    }
}

#[derive(Debug)]
#[must_use = "the wallpaper is painted by `draw`"]
pub(crate) struct Draw<'a, 'ctx> {
    ctx: &'a mut PaintCtx<'ctx>,
    bounds: Rect,
    picture: Option<Shown<'a>>,
    look: Look,
    through: Option<RoundedRect>,
}

impl<'a, 'ctx> Draw<'a, 'ctx> {
    fn new(
        ctx: &'a mut PaintCtx<'ctx>,
        bounds: Rect,
        picture: Option<Shown<'a>>,
        look: Look,
    ) -> Self {
        Self {
            ctx,
            bounds,
            picture,
            look,
            through: None,
        }
    }

    pub(crate) fn through(mut self, shape: impl Into<RoundedRect>) -> Self {
        self.through = Some(shape.into());
        self
    }

    pub(crate) fn draw(self) {
        let Some((picture, restyle)) = self.picture else {
            return;
        };
        let (bounds, look) = (self.bounds, self.look);
        let shape = self.through.unwrap_or_else(|| RoundedRect::rect(bounds));
        self.ctx.clipped(shape, |ctx| {
            picture.draw_looking(ctx, bounds, restyle, look);
        });
    }
}
