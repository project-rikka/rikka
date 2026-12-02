use rikka_types::Rect;
use rikka_ui::{ComputedImage, ImageSource, PaintCtx, motion};

use crate::ThemeWallpaper;

#[derive(Debug, Default)]
pub struct Restyle {
    shown: Option<ComputedImage>,
    leaving: Option<ComputedImage>,
}

impl Restyle {
    pub fn draw(&mut self, ctx: &mut PaintCtx<'_>, wallpaper: ThemeWallpaper, content: Rect) {
        let Some(image) = wallpaper.image(ctx.theme()) else {
            return;
        };
        if self.shown.as_ref().map(ComputedImage::id) != Some(image.id()) {
            self.leaving = self.shown.replace(image);
        }
        self.paint(ctx, content);
    }

    pub fn draw_held(&mut self, ctx: &mut PaintCtx<'_>, wallpaper: ThemeWallpaper, content: Rect) {
        if self.shown.is_none() {
            self.shown = wallpaper.image(ctx.theme());
        }
        self.paint(ctx, content);
    }

    fn paint(&mut self, ctx: &mut PaintCtx<'_>, content: Rect) {
        let Some(image) = self.shown.clone() else {
            return;
        };
        let shown = match &self.leaving {
            Some(leaving) => {
                ctx.draw_image(content, ImageSource::Computed(leaving.clone()));
                ctx.play(("theme-wallpaper", image.id()), motion::COLOR)
            }
            None => 1.0,
        };
        ctx.with_opacity(shown, |ctx| {
            ctx.draw_image(content, ImageSource::Computed(image));
        });
        if shown >= 1.0 {
            self.leaving = None;
        }
    }
}
