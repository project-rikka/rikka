use rikka_theme_wallpaper::Restyle;
use rikka_types::RoundedRect;
use rikka_ui::{Element, Layout, Length, PaintCtx, Quad, View, Widget};
use shell_wallpaper::Picture;

const BLUR: f32 = 32.0;

#[derive(Debug)]
pub(crate) struct Backdrop {
    pub(crate) picture: Option<Picture>,
}

impl Widget for Backdrop {
    type State = Restyle;

    fn layout(&self) -> Layout {
        Layout::row().size(Length::FILL, Length::FILL)
    }

    fn paint(&self, restyle: &mut Restyle, ctx: &mut PaintCtx<'_>) {
        let bounds = ctx.bounds();
        if let Some(picture) = &self.picture {
            ctx.clipped(RoundedRect::rect(bounds), |ctx| {
                picture.draw_restyled(ctx, bounds, restyle);
            });
        }
        ctx.draw_quad(Quad::new(bounds).blur(BLUR));
    }

    fn debug_name(&self) -> &'static str {
        "LockBackdrop"
    }
}

impl View for Backdrop {
    fn build(self) -> Element {
        Element::new(self)
    }
}
