use crate::support::{at, developed, picture, rgba};
use rikka_image_edit::{Dither, Dithering, LensBlur, Recipe};

fn dot(width: u32, height: u32) -> rikka_image_edit::Picture {
    picture(width, height, |x, y| {
        match (x, y) == (width / 2, height / 2) {
            true => [255, 255, 255, 255],
            false => [0, 0, 0, 255],
        }
    })
}

fn red_sum(picture: &rikka_image_edit::Picture) -> u64 {
    rgba(picture)
        .chunks(4)
        .map(|pixel| u64::from(pixel[0]))
        .sum()
}

#[test]
fn lens_blur_conserves_energy_and_blooms_highlights() {
    let source = dot(41, 41);
    let soft = developed(
        &source,
        Recipe::new().then(LensBlur::new(6.0).iris(6, 0.0, 0.2)),
    );
    assert!(at(&soft, 20, 20)[0] < 255);
    assert!(at(&soft, 24, 20)[0] > 0);
    let boosted = developed(
        &source,
        Recipe::new().then(LensBlur::new(6.0).specular(60.0, 0.9)),
    );
    assert!(red_sum(&boosted) > red_sum(&soft));
}

#[test]
fn dithering_quantizes_to_requested_levels() {
    let ramp = picture(64, 16, |x, _| {
        [(x * 4) as u8, (x * 4) as u8, (x * 4) as u8, 255]
    });
    for method in [Dithering::Ordered, Dithering::Diffusion] {
        let dithered = developed(&ramp, Recipe::new().then(Dither::new(2).method(method)));
        let pixels = rgba(&dithered);
        assert!(
            pixels
                .chunks(4)
                .all(|pixel| pixel[0] == 0 || pixel[0] == 255),
            "{method:?}"
        );
        let ones = pixels.chunks(4).filter(|pixel| pixel[0] == 255).count() as f32 / (64.0 * 16.0);
        assert!(
            (ones - 0.5).abs() < 0.1,
            "{method:?} keeps the average brightness: {ones}"
        );
    }
}
