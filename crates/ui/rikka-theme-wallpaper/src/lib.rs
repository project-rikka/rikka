mod painting;
mod restyle;
mod scheme;
mod shared;
mod view;

use rikka_theme::Theme;
use rikka_types::Size;
use rikka_ui::{ComputedImage, ImageSource};

pub use painting::Painting;
pub use restyle::Restyle;
pub use view::{ThemeWallpaperView, theme_wallpaper};

use crate::scheme::Scheme;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ThemeWallpaper {
    width: u32,
    height: u32,
}

impl ThemeWallpaper {
    pub const THUMBNAIL: ThemeWallpaper = ThemeWallpaper {
        width: 512,
        height: 288,
    };

    #[must_use]
    pub fn new(width: u32, height: u32) -> ThemeWallpaper {
        ThemeWallpaper {
            width: width.max(1),
            height: height.max(1),
        }
    }

    #[must_use]
    pub fn natural_size(self) -> Size {
        #[expect(
            clippy::cast_precision_loss,
            reason = "wallpaper extents stay far below 2^24 pixels"
        )]
        Size::new(self.width as f32, self.height as f32)
    }

    #[must_use]
    pub fn source(self, theme: &Theme) -> Option<ImageSource> {
        self.image(theme).map(ImageSource::Computed)
    }

    #[must_use]
    pub fn painting(self, theme: &Theme) -> Painting {
        Painting {
            scheme: Scheme::of(theme),
            extent: [self.width, self.height],
        }
    }

    fn image(self, theme: &Theme) -> Option<ComputedImage> {
        shared::painted(self.painting(theme))
    }
}
