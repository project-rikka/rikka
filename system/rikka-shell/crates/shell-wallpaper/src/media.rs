use std::sync::Arc;

use futures_util::StreamExt;
use futures_util::stream::BoxStream;
use rikka_theme::Theme;
use rikka_theme_wallpaper::{Restyle, ThemeWallpaper};
use rikka_types::Rect;
use rikka_ui::{ImageSource, PaintCtx, Sprite, VideoController, VideoState};

#[derive(Clone, Debug)]
pub enum Media {
    Still(Arc<Picture>),
    Video(VideoController),
    Theme(ThemeWallpaper),
}

impl Media {
    pub(crate) fn is_still(&self) -> bool {
        matches!(self, Media::Still(_) | Media::Theme(_))
    }

    pub fn is_ready(&self) -> bool {
        match self {
            Media::Still(_) | Media::Theme(_) => true,
            Media::Video(controller) => controller.size().is_some(),
        }
    }

    pub(crate) fn failure(&self) -> Option<String> {
        match self {
            Media::Still(_) | Media::Theme(_) => None,
            Media::Video(controller) => (controller.state() == VideoState::Failed).then(|| {
                controller
                    .error()
                    .unwrap_or_else(|| "playback failed".into())
            }),
        }
    }

    pub fn changes(&self) -> BoxStream<'static, ()> {
        match self {
            Media::Still(_) | Media::Theme(_) => futures_util::stream::empty().boxed(),
            Media::Video(controller) => controller.changes().boxed(),
        }
    }

    pub fn picture(&self) -> Picture {
        match self {
            Media::Still(picture) => (**picture).clone(),
            Media::Video(controller) => Picture::from(ImageSource::Video(controller.clone())),
            Media::Theme(wallpaper) => Picture(Drawn::Theme(*wallpaper)),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Picture(Drawn);

#[derive(Clone, Debug)]
enum Drawn {
    Image {
        source: ImageSource,
        placeholder: Option<ImageSource>,
    },
    Theme(ThemeWallpaper),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Look {
    Following,
    Held,
}

impl Picture {
    #[must_use]
    pub fn is_drawable(&self, theme: &Theme) -> bool {
        match &self.0 {
            Drawn::Image { source, .. } => source.natural_size().is_some(),
            Drawn::Theme(wallpaper) => wallpaper.source(theme).is_some(),
        }
    }

    #[must_use]
    pub(crate) fn standing_in_with(self, placeholder: &Picture) -> Picture {
        match (self.0, &placeholder.0) {
            (Drawn::Image { source, .. }, Drawn::Image { source: shown, .. }) => {
                Picture(Drawn::Image {
                    source,
                    placeholder: Some(shown.clone()),
                })
            }
            (drawn, _) => Picture(drawn),
        }
    }

    pub fn draw(&self, ctx: &mut PaintCtx<'_>, within: Rect) {
        let content = self.place(within);
        match &self.0 {
            Drawn::Image {
                source,
                placeholder,
            } => {
                draw_image(ctx, content, source, placeholder.as_ref());
            }
            Drawn::Theme(wallpaper) => {
                if let Some(source) = wallpaper.source(ctx.theme()) {
                    ctx.draw_image(content, source);
                }
            }
        }
    }

    pub fn draw_restyled(&self, ctx: &mut PaintCtx<'_>, within: Rect, restyle: &mut Restyle) {
        self.draw_looking(ctx, within, restyle, Look::Following);
    }

    pub(crate) fn draw_looking(
        &self,
        ctx: &mut PaintCtx<'_>,
        within: Rect,
        restyle: &mut Restyle,
        look: Look,
    ) {
        let Drawn::Theme(wallpaper) = &self.0 else {
            return self.draw(ctx, within);
        };
        let content = self.place(within);
        match look {
            Look::Following => restyle.draw(ctx, *wallpaper, content),
            Look::Held => restyle.draw_held(ctx, *wallpaper, content),
        }
    }

    fn place(&self, within: Rect) -> Rect {
        let natural = match &self.0 {
            Drawn::Image { source, .. } => source.natural_size(),
            Drawn::Theme(wallpaper) => Some(wallpaper.natural_size()),
        };
        crate::FIT.place(within, natural.unwrap_or(within.size))
    }
}

fn draw_image(
    ctx: &mut PaintCtx<'_>,
    content: Rect,
    source: &ImageSource,
    placeholder: Option<&ImageSource>,
) {
    match placeholder {
        Some(placeholder) => {
            ctx.draw_sprite(Sprite::new(content, source.clone()).placeholder(placeholder.clone()));
        }
        None => ctx.draw_image(content, source.clone()),
    }
}

impl From<ImageSource> for Picture {
    fn from(source: ImageSource) -> Picture {
        Picture(Drawn::Image {
            source,
            placeholder: None,
        })
    }
}
