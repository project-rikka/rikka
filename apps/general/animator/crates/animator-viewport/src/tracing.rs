use animator_stage::ReferenceOverlay;
use rikka_app::prelude::*;
use rikka_types::PixelSize;

const PRESENCE: &str = "animator.reference";
const REVEAL: motion::Wipe = motion::Wipe::Right;

#[derive(Clone, Debug, PartialEq)]
pub struct Tracing {
    pub overlay: ReferenceOverlay,
    pub opacity: f32,
    pub shown: bool,
}

impl Tracing {
    pub(crate) fn paint(&self, ctx: &mut PaintCtx<'_>, frame: Rect, pixels: PixelSize) {
        let progress = ctx.presence(PRESENCE, self.shown, motion::UNVEIL, motion::SLIDE_OUT);
        if progress <= 0.0 {
            return;
        }
        let Some((texture, size)) = self.overlay.picture(frame, pixels.width, pixels.height) else {
            return;
        };
        let picture = Size::new(size.width as f32, size.height as f32);
        let fitted = (frame.width() / picture.width).min(frame.height() / picture.height);
        let width = picture.width * fitted;
        let height = picture.height * fitted;
        let placed = Rect::new(
            frame.x() + (frame.width() - width) / 2.0,
            frame.y() + (frame.height() - height) / 2.0,
            width,
            height,
        );
        let opacity = self.opacity;
        ctx.clipped(REVEAL.revealed(placed, progress), |ctx| {
            ctx.with_opacity(opacity, |ctx| ctx.draw_image(placed, (texture, picture)));
        });
    }
}
