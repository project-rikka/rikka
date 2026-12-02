use rikka_image_edit::{Invert, Operation, Recipe};

use crate::support::*;
use paint_document::{Action, PixelChange};

fn inverted(document: &mut Document, layer: LayerId) -> Change {
    develop(document, layer, Recipe::new().then(Invert))
}

#[test]
fn undo_redo_restores_developed_picture() {
    let mut document = opened_picture("undo-develop.png", 2, &[RED, BLUE]);
    let bottom = bottom(&document);
    inverted(&mut document, bottom);
    let developed = whole_pixels(&document);

    let undone = edit(&mut document, Edit::Undo);
    assert_eq!(whole_pixels(&document), [RED, BLUE].concat());
    assert_eq!(undone.pixels, PixelChange::Content);
    assert!(undone.history);

    edit(&mut document, Edit::Redo);
    assert_eq!(whole_pixels(&document), developed);
    assert_eq!(
        document.history().actions(),
        [Action::Open, Action::Develop(Operation::Invert(Invert))]
    );
    assert!(edit(&mut document, Edit::Redo).is_none());
}
