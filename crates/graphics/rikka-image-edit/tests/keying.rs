use crate::support::{at, developed, picture};
use rikka_image_edit::{ChromaKey, Recipe};
use rikka_types::Color;

fn green() -> Color {
    Color::rgb(0.0, 1.0, 0.0)
}

#[test]
fn chroma_key_clears_key_color() {
    let split = picture(8, 2, |x, _| match x < 4 {
        true => [10, 240, 20, 255],
        false => [200, 150, 120, 255],
    });

    let keyed = developed(&split, Recipe::new().then(ChromaKey::new(green())));

    assert_eq!(at(&keyed, 1, 1)[3], 0);
    assert_eq!(at(&keyed, 6, 1)[3], 255);
}
