use std::time::Duration;

use rikka_picture::{ComputedImage, SharedGpu, WeakComputedImage};
use rikka_sync::Mutex;

use crate::painting::Painting;

static PAINTED: Mutex<Painted> = Mutex::new(Painted {
    held: Vec::new(),
    refused: None,
});

struct Painted {
    held: Vec<(Painting, WeakComputedImage)>,
    refused: Option<Painting>,
}

pub(crate) fn painted(painting: Painting) -> Option<ComputedImage> {
    let mut painted = PAINTED.lock();
    painted.held.retain(|(_, image)| !image.is_dropped());
    if let Some(image) = painted
        .held
        .iter()
        .find(|(held, _)| *held == painting)
        .and_then(|(_, image)| image.upgrade())
    {
        return Some(image);
    }
    if painted.refused == Some(painting) {
        return None;
    }
    let Some(compute) = SharedGpu::compute(Duration::ZERO) else {
        tracing::warn!("the theme wallpaper requires GPU compute");
        painted.refused = Some(painting);
        return None;
    };
    match painting.paint(&compute) {
        Ok(frame) => {
            let image = ComputedImage::new();
            image.show(frame);
            painted.held.push((painting, image.downgrade()));
            Some(image)
        }
        Err(error) => {
            let [width, height] = painting.extent;
            tracing::warn!("failed to paint the {width}x{height} theme wallpaper: {error}");
            painted.refused = Some(painting);
            None
        }
    }
}
