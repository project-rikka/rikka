use crate::support::{at, developed, flat};
use rikka_image_edit::{Invert, Mask, QuarterTurn, Recipe, Resize, Step};

#[test]
fn mask_confines_step() {
    let grey = flat(20, 20, [100, 100, 100, 255]);
    let inside = developed(
        &grey,
        Recipe::new().then(Step::new(Invert).masked(Mask::rectangle(5.0, 5.0, 10.0, 10.0))),
    );
    assert_eq!(at(&inside, 10, 10)[0], 155);
    assert_eq!(at(&inside, 2, 2)[0], 100);
    let outside = developed(
        &grey,
        Recipe::new()
            .then(Step::new(Invert).masked(Mask::rectangle(5.0, 5.0, 10.0, 10.0).inverted())),
    );
    assert_eq!(at(&outside, 10, 10)[0], 100);
    assert_eq!(at(&outside, 2, 2)[0], 155);
}

#[test]
fn rejects_masked_reshaping_step() {
    let grey = flat(8, 6, [100, 100, 100, 255]);
    let recipe = Recipe::new().then(Step::new(Resize::new(4, 4)).opacity(0.5));
    assert!(grey.develop(&recipe).is_err());
    let recipe = Recipe::new()
        .then(Step::new(QuarterTurn::Clockwise).masked(Mask::rectangle(0.0, 0.0, 2.0, 2.0)));
    assert!(grey.develop(&recipe).is_err());
}
