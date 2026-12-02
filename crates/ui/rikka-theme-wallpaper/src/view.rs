use rikka_types::{CornerRadii, RoundedRect};
use rikka_ui::{Layout, MeasureSpec, PaintCtx, Style, Widget};
use rikka_widgets::ImageFit;

use crate::{Restyle, ThemeWallpaper};

#[must_use]
#[derive(Widget)]
pub struct ThemeWallpaperView {
    #[debug]
    wallpaper: ThemeWallpaper,
    radii: CornerRadii,
    #[style]
    style: Style,
}

pub fn theme_wallpaper(wallpaper: ThemeWallpaper) -> ThemeWallpaperView {
    ThemeWallpaperView {
        wallpaper,
        radii: CornerRadii::ZERO,
        style: Style::default(),
    }
}

impl ThemeWallpaperView {
    pub fn radius(mut self, radii: impl Into<CornerRadii>) -> Self {
        self.radii = radii.into();
        self
    }
}

impl Widget for ThemeWallpaperView {
    type State = Restyle;

    fn layout(&self) -> Layout {
        Layout::DEFAULT.with(&self.style)
    }

    fn measure(&self) -> Option<MeasureSpec> {
        Some(MeasureSpec::Fixed(self.wallpaper.natural_size()))
    }

    fn paint(&self, restyle: &mut Restyle, ctx: &mut PaintCtx<'_>) {
        let bounds = ctx.bounds();
        if bounds.is_empty() {
            return;
        }
        let content = ImageFit::Cover.place(bounds, self.wallpaper.natural_size());
        let clip = RoundedRect::new(bounds, self.radii.clamp_for_size(bounds.size));
        ctx.clipped(clip, |ctx| restyle.draw(ctx, self.wallpaper, content));
    }

    fn same(&self, other: &Self) -> bool {
        self.wallpaper == other.wallpaper && self.radii == other.radii && self.style == other.style
    }
}
