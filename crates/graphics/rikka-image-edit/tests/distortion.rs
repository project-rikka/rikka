use crate::support::{developed, flat, rgba};
use rikka_image_edit::{FractalNoise, Recipe};

#[test]
fn fractal_noise_is_seeded_and_spread() {
    let canvas = flat(48, 48, [0, 0, 0, 0]);
    let noise = |seed| {
        developed(
            &canvas,
            Recipe::new().then(FractalNoise::new(8.0).seed(seed)),
        )
    };

    let first = rgba(&noise(3));
    assert_eq!(first, rgba(&noise(3)));
    assert_ne!(first, rgba(&noise(4)));
    let values: Vec<u8> = first.chunks(4).map(|pixel| pixel[0]).collect();
    let low = *values.iter().min().unwrap();
    let high = *values.iter().max().unwrap();
    assert!(low < 100 && high > 156, "{low}..{high}");
    assert!(first.chunks(4).all(|pixel| pixel[3] == 255));
    assert!(first.chunks(4).all(|pixel| pixel[0] == pixel[1]));

    let colored = rgba(&developed(
        &canvas,
        Recipe::new().then(FractalNoise::new(8.0).seed(3).colored()),
    ));
    assert!(colored.chunks(4).any(|pixel| pixel[0] != pixel[1]));
}
