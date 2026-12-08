use std::time::Duration;

use rikka_picture::{ComputedImage, SharedGpu, WeakComputedImage};
use rikka_sync::Mutex;

use crate::painting;
use crate::scheme::Scheme;

static PAINTED: Mutex<Painted> = Mutex::new(Painted {
    held: Vec::new(),
    refused: None,
});

struct Painted {
    held: Vec<(Key, WeakComputedImage)>,
    refused: Option<Key>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Key {
    scheme: Scheme,
    extent: [u32; 2],
}

pub(crate) fn painted(scheme: Scheme, extent: [u32; 2]) -> Option<ComputedImage> {
    let key = Key { scheme, extent };
    let mut painted = PAINTED.lock();
    painted.held.retain(|(_, image)| !image.is_dropped());
    if let Some(image) = painted
        .held
        .iter()
        .find(|(held, _)| *held == key)
        .and_then(|(_, image)| image.upgrade())
    {
        return Some(image);
    }
    if painted.refused == Some(key) {
        return None;
    }
    let Some(compute) = SharedGpu::compute(Duration::ZERO) else {
        tracing::warn!("the theme wallpaper requires GPU compute");
        painted.refused = Some(key);
        return None;
    };
    match painting::paint(&compute, &scheme, extent) {
        Ok(frame) => {
            let image = ComputedImage::new();
            image.show(frame);
            painted.held.push((key, image.downgrade()));
            Some(image)
        }
        Err(error) => {
            tracing::warn!(
                "failed to paint the {}x{} theme wallpaper: {error}",
                extent[0],
                extent[1]
            );
            painted.refused = Some(key);
            None
        }
    }
}
