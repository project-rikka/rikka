use crate::support::{at, developed, flat};
use rikka_image_edit::{Recipe, Stamp};

fn square(side: u32, texel: [u8; 4]) -> Vec<u8> {
    (0..side * side).flat_map(|_| texel).collect()
}

#[test]
fn stamp_composites_at_position() {
    let white = flat(20, 20, [255, 255, 255, 255]);
    let stamp = Stamp::new(4, 4, square(4, [255, 0, 0, 255]))
        .expect("valid stamp")
        .with_position(5, 6);

    let stamped = developed(&white, Recipe::new().then(stamp));

    assert_eq!(at(&stamped, 5, 6), [255, 0, 0, 255]);
    assert_eq!(at(&stamped, 8, 9), [255, 0, 0, 255]);
    assert_eq!(at(&stamped, 4, 6), [255, 255, 255, 255]);
    assert_eq!(at(&stamped, 9, 9), [255, 255, 255, 255]);
}
