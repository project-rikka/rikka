use std::path::PathBuf;

use rikka_image_edit::{Mask, Picture, Place, Recipe, Resampling, Step};

/// How an image fills the area it is placed in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Fit {
    /// Whole and centered, never enlarged.
    #[default]
    Inside,
    /// Whole and centered, as large as fits.
    Contain,
    /// Filling the area, cut off where it sticks out.
    Cover,
    /// Filling the area, ignoring its own proportions.
    Stretch,
}

/// An image file that becomes a layer of its own; without an `area` it goes
/// inside the whole canvas.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedImage {
    pub path: PathBuf,
    pub name: String,
    pub area: Option<[f32; 4]>,
    pub fit: Fit,
}

impl PlacedImage {
    #[must_use]
    pub fn new(path: PathBuf, name: impl Into<String>) -> PlacedImage {
        PlacedImage {
            path,
            name: name.into(),
            area: None,
            fit: Fit::default(),
        }
    }

    pub(crate) fn recipe(&self, picture: Picture, canvas: (u32, u32)) -> Recipe {
        let [x, y, width, height] =
            self.area
                .unwrap_or([0.0, 0.0, canvas.0 as f32, canvas.1 as f32]);
        let (across, down) = (
            width / picture.width() as f32,
            height / picture.height() as f32,
        );
        let (across, down) = match self.fit {
            Fit::Inside => (across.min(down).min(1.0), across.min(down).min(1.0)),
            Fit::Contain => (across.min(down), across.min(down)),
            Fit::Cover => (across.max(down), across.max(down)),
            Fit::Stretch => (across, down),
        };
        let centered = |start: f32, room: f32, side: u32, scale: f32| {
            let offset = start + (room - side as f32 * scale) / 2.0;
            match scale == 1.0 {
                true => offset.round(),
                false => offset,
            }
        };
        let left = centered(x, width, picture.width(), across);
        let top = centered(y, height, picture.height(), down);
        let placed = Step::new(
            Place::new(
                picture,
                [[across, 0.0, left], [0.0, down, top], [0.0, 0.0, 1.0]],
            )
            .resampling(Resampling::Bicubic),
        );
        Recipe::new().then(match self.fit {
            Fit::Cover => placed.masked(Mask::rectangle(x, y, width, height)),
            Fit::Inside | Fit::Contain | Fit::Stretch => placed,
        })
    }
}
