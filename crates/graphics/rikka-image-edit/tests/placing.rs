use crate::support::{at, developed, flat};
use rikka_image_edit::{Place, Recipe, Reposition};

fn moved(x: f32, y: f32) -> [[f32; 3]; 3] {
    [[1.0, 0.0, x], [0.0, 1.0, y], [0.0, 0.0, 1.0]]
}

#[test]
fn placement_follows_matrix() {
    let white = flat(20, 20, [255, 255, 255, 255]);
    let red = flat(4, 4, [255, 0, 0, 255]);

    let placed = developed(&white, Recipe::new().then(Place::new(red, moved(5.0, 6.0))));

    assert_eq!(at(&placed, 5, 6), [255, 0, 0, 255]);
    assert_eq!(at(&placed, 8, 9), [255, 0, 0, 255]);
    assert_eq!(at(&placed, 4, 6), [255, 255, 255, 255]);
    assert_eq!(at(&placed, 9, 9), [255, 255, 255, 255]);
    assert_eq!(at(&placed, 5, 10), [255, 255, 255, 255]);
}

#[test]
fn rejects_singular_placement() {
    let white = flat(4, 4, [255, 255, 255, 255]);
    let flattened = Place::new(
        white.clone(),
        [[1.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
    );
    assert!(white.develop(&Recipe::new().then(flattened)).is_err());
}

#[test]
fn repositioning_moves_a_picture_within_its_canvas() {
    let red = flat(8, 8, [255, 0, 0, 255]);
    let moved = Reposition::new([[0.5, 0.0, 4.0], [0.0, 0.5, 2.0], [0.0, 0.0, 1.0]]);
    let placed = developed(&red, Recipe::new().then(moved));

    assert_eq!(at(&placed, 5, 3), [255, 0, 0, 255]);
    assert_eq!(at(&placed, 1, 1)[3], 0);
    assert_eq!(at(&placed, 6, 7)[3], 0);
}
