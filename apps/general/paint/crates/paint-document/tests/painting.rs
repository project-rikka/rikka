use rikka_image_edit::{Brush, BrushStroke, Ink, Marks, Operation, Recipe};
use rikka_types::{Color, Point};

use crate::support::*;
use paint_document::{Action, PixelChange};

fn across(brush: Brush, ink: Ink, y: f32, width: f32) -> Recipe {
    let stroke = BrushStroke::from_points(brush, ink, [Point::new(0.0, y), Point::new(width, y)])
        .expect("stroke has points");
    Recipe::new().then(Marks::new([stroke]))
}

#[test]
fn brush_stroke_is_one_history_entry() {
    let mut document = opened_picture("brush.png", 8, &[WHITE; 64]);
    let bottom = bottom(&document);

    let change = develop(
        &mut document,
        bottom,
        across(Brush::new(3.0), Ink::Paint(Color::BLACK), 4.5, 8.0),
    );

    assert_eq!(change.pixels, PixelChange::Content);
    assert_eq!(pixel_at(&document, 3, 4), [0, 0, 0, 255]);
    assert_eq!(pixel_at(&document, 3, 0), WHITE);
    assert!(matches!(
        document.history().actions(),
        [Action::Open, Action::Develop(Operation::Marks(_))]
    ));
    edit(&mut document, Edit::Undo);
    assert_eq!(pixel_at(&document, 3, 4), WHITE);
    edit(&mut document, Edit::Redo);
    assert_eq!(pixel_at(&document, 3, 4), [0, 0, 0, 255]);
}
