use rikka_image::{ColorType, Error, Filter, Image, Orientation, Region};
use rikka_types::Color;

use crate::support::{close, gradient, solid};

#[test]
fn crop_clips_to_image_and_rejects_outside_region() {
    let source = gradient(10, 10);

    let inside = source.crop(Region::new(2, 2, 4, 4)).expect("crops");
    assert_eq!(inside.dimensions(), (4, 4));
    assert_eq!(inside.pixel(0, 0), source.pixel(2, 2));

    let clipped = source.crop(Region::new(8, 8, 100, 100)).expect("crops");
    assert_eq!(clipped.dimensions(), (2, 2));

    let error = source
        .crop(Region::new(20, 20, 4, 4))
        .expect_err("nothing to crop");
    assert!(
        matches!(error, Error::RegionOutOfBounds { .. }),
        "{error:?}"
    );
}

#[test]
fn resize_modes_and_thumbnail_never_upscales() {
    let source = gradient(100, 50);
    let size =
        |resized: rikka_image::Result<rikka_image::Image>| resized.expect("resizes").dimensions();

    assert_eq!(
        size(source.resize_to_fit(50, 50, Filter::Lanczos3)),
        (50, 25)
    );
    assert_eq!(
        size(source.resize_exact(33, 33, Filter::Bilinear)),
        (33, 33)
    );

    let small = gradient(10, 10);
    assert_eq!(
        small.clone().thumbnail(100, 100).expect("thumbnail fits"),
        small
    );
    assert_eq!(size(small.clone().thumbnail(4, 8)), (4, 4));

    assert!(matches!(
        small.resize_exact(0, 10, Filter::Bilinear),
        Err(Error::InvalidSize { .. })
    ));
}

#[test]
fn every_layout_resizes_like_its_rgba_form() {
    let source = gradient(64, 48);
    let layouts = [
        (ColorType::L8, ColorType::Rgba8),
        (ColorType::La8, ColorType::Rgba8),
        (ColorType::Rgb8, ColorType::Rgba8),
        (ColorType::Rgba8, ColorType::Rgba8),
        (ColorType::L16, ColorType::Rgba16),
        (ColorType::Rgb16, ColorType::Rgba16),
        (ColorType::Rgb32F, ColorType::Rgba32F),
    ];
    for (layout, wide) in layouts {
        let stored = source.convert(layout);
        let resized = stored
            .resize_exact(20, 15, Filter::Lanczos3)
            .expect("resizes");
        let reference = stored
            .convert(wide)
            .resize_exact(20, 15, Filter::Lanczos3)
            .expect("resizes")
            .convert(layout);

        assert_eq!(resized.color(), layout);
        assert_eq!(resized.dimensions(), (20, 15));
        for (x, y) in (0..20).flat_map(|x| (0..15).map(move |y| (x, y))) {
            let (found, expected) = (resized.pixel(x, y), reference.pixel(x, y));
            assert!(
                close(found.expect("inside"), expected.expect("inside")),
                "{layout:?} at {x},{y}: {found:?} != {expected:?}"
            );
        }
    }
}

fn turned_source(
    orientation: Orientation,
    (x, y): (u32, u32),
    (width, height): (u32, u32),
) -> (u32, u32) {
    match orientation {
        Orientation::Upright => (x, y),
        Orientation::Rotate90 => (y, height - 1 - x),
        Orientation::Rotate180 => (width - 1 - x, height - 1 - y),
        Orientation::Rotate270 => (width - 1 - y, x),
        Orientation::FlipHorizontal => (width - 1 - x, y),
        Orientation::FlipVertical => (x, height - 1 - y),
        Orientation::Rotate90FlipHorizontal => (y, x),
        Orientation::Rotate270FlipHorizontal => (width - 1 - y, height - 1 - x),
    }
}

fn texels(image: &Image) -> Vec<&[u8]> {
    let bytes = image.as_bytes();
    bytes
        .chunks_exact(bytes.len() / image.pixel_count() as usize)
        .collect()
}

#[test]
fn orientations_move_every_pixel_of_every_layout() {
    let orientations = [
        Orientation::Upright,
        Orientation::Rotate90,
        Orientation::Rotate180,
        Orientation::Rotate270,
        Orientation::FlipHorizontal,
        Orientation::FlipVertical,
        Orientation::Rotate90FlipHorizontal,
        Orientation::Rotate270FlipHorizontal,
    ];
    let layouts = [
        ColorType::L8,
        ColorType::La8,
        ColorType::Rgb8,
        ColorType::Rgba8,
        ColorType::Rgba16,
        ColorType::Rgb32F,
    ];
    let size = (37, 21);
    for layout in layouts {
        let source = gradient(size.0, size.1).convert(layout);
        let stored = texels(&source);
        for orientation in orientations {
            let mut turned = source.clone();
            turned.apply_orientation(orientation);
            let (width, height) = match orientation.swaps_axes() {
                true => (size.1, size.0),
                false => size,
            };

            assert_eq!(turned.dimensions(), (width, height), "{orientation:?}");
            let found = texels(&turned);
            for (x, y) in (0..width).flat_map(|x| (0..height).map(move |y| (x, y))) {
                let (from_x, from_y) = turned_source(orientation, (x, y), size);
                assert_eq!(
                    found[(y * width + x) as usize],
                    stored[(from_y * size.0 + from_x) as usize],
                    "{layout:?} {orientation:?} at {x},{y}"
                );
            }
        }
    }
}

#[test]
fn overlay_blends_alpha_and_paste_replaces() {
    let red = Color::rgb(1.0, 0.0, 0.0);
    let blue_half = Color::rgba(0.0, 0.0, 1.0, 0.5);
    let top = solid(2, 2, blue_half, ColorType::Rgba8);

    let composed = solid(4, 4, red, ColorType::Rgb8).overlay(&top, 1, 1);
    assert_eq!(composed.color(), ColorType::Rgb8);
    assert!(close(
        composed.pixel(1, 1).expect("inside"),
        Color::rgb(0.5, 0.0, 0.5)
    ));
    assert!(close(composed.pixel(0, 0).expect("inside"), red));

    let mut pasted = solid(4, 4, red, ColorType::Rgba8);
    pasted.paste_in_place(&top, -1, -1);
    assert_eq!(pasted.dimensions(), (4, 4));
    assert!(close(pasted.pixel(0, 0).expect("inside"), blue_half));
    assert!(close(pasted.pixel(1, 1).expect("inside"), red));
}
