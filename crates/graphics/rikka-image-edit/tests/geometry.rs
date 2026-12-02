use crate::support::{at, close, developed, picture};
use rikka_image_edit::{Recipe, Resampling, Resize, Transform};

#[test]
fn halving_checkerboard_averages() {
    let checker = picture(16, 16, |x, y| match (x + y) % 2 {
        0 => [255, 255, 255, 255],
        _ => [0, 0, 0, 255],
    });
    let halved = developed(
        &checker,
        Recipe::new().then(Resize::new(8, 8).resampling(Resampling::Bilinear)),
    );
    let expected = ((0.5f32.powf(1.0 / 2.4) * 1.055 - 0.055) * 255.0).round() as u8;
    assert!(
        close(at(&halved, 4, 4)[0], expected, 3),
        "averaged in linear light"
    );
    let nearest = developed(
        &checker,
        Recipe::new().then(Resize::new(32, 32).resampling(Resampling::Nearest)),
    );
    assert_eq!(at(&nearest, 0, 0), [255, 255, 255, 255]);
    assert_eq!(at(&nearest, 2, 0), [0, 0, 0, 255]);
}

#[test]
fn perspective_maps_corners() {
    let source = picture(20, 20, |x, _| match x < 10 {
        true => [255, 0, 0, 255],
        false => [0, 0, 255, 255],
    });
    let identity = Transform::corners(
        (20, 20),
        [(0.0, 0.0), (20.0, 0.0), (20.0, 20.0), (0.0, 20.0)],
        20,
        20,
    )
    .unwrap();
    let same = developed(&source, Recipe::new().then(identity));
    assert!(close(at(&same, 3, 3)[0], 255, 1) && close(at(&same, 16, 3)[2], 255, 1));
    let squeezed = Transform::corners(
        (20, 20),
        [(5.0, 0.0), (15.0, 0.0), (20.0, 20.0), (0.0, 20.0)],
        20,
        20,
    )
    .unwrap();
    let narrowed = developed(&source, Recipe::new().then(squeezed));
    assert_eq!(
        at(&narrowed, 1, 0)[3],
        0,
        "outside the quadrilateral is clear"
    );
    assert!(close(at(&narrowed, 10, 19)[3], 255, 1));
}
