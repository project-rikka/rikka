use crate::support::{at, developed, flat};
use rikka_image_edit::{FillRule, Invert, Mask, Path, Recipe, Step};
use rikka_types::Point;

fn triangle() -> Path {
    Path::polygon([
        Point::new(2.0, 2.0),
        Point::new(18.0, 2.0),
        Point::new(2.0, 18.0),
    ])
}

fn inverted_within(mask: Mask) -> rikka_image_edit::Picture {
    developed(
        &flat(20, 20, [0, 0, 0, 255]),
        Recipe::new().then(Step::new(Invert).masked(mask)),
    )
}

#[test]
fn path_mask_confines_step() {
    let masked = inverted_within(Mask::path(triangle(), FillRule::NonZero));

    assert_eq!(at(&masked, 4, 4)[0], 255);
    assert_eq!(at(&masked, 15, 15)[0], 0);
    assert_eq!(at(&masked, 1, 10)[0], 0);
    let slanted = at(&masked, 10, 9)[0];
    assert!(
        slanted > 0 && slanted < 255,
        "the slanted edge is smoothed: {slanted}"
    );
}
