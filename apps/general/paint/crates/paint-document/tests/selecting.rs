use crate::support::*;
use paint_document::{Action, Area, Combine, Flood, FloodMode};

fn last_action(document: &Document) -> Action {
    let history = document.history();
    history.actions()[history.current()].clone()
}

fn selection_at(document: &Document, x: u32, y: u32) -> u8 {
    document.selection().coverage(x, y)
}

#[test]
fn magic_wand_global_and_contiguous() {
    let mut document = opened_picture(
        "select-wand.png",
        6,
        &[
            RED, RED, BLUE, RED, RED, BLUE, RED, RED, BLUE, RED, RED, BLUE,
        ],
    );
    let wand = Flood::from_point(0.5, 0.5).anti_aliased(false);

    edit(
        &mut document,
        Edit::MagicWand {
            flood: wand,
            combine: Combine::Replace,
        },
    );
    assert_eq!(
        last_action(&document),
        Action::Select(SelectionAction::MagicWand)
    );
    assert_eq!(document.selection().rectangular(), Some(Area::sized(2, 2)));

    edit(
        &mut document,
        Edit::MagicWand {
            flood: wand.mode(FloodMode::Global),
            combine: Combine::Replace,
        },
    );
    assert_eq!(selection_at(&document, 3, 1), 255);
    assert_eq!(selection_at(&document, 2, 1), 0);

    edit(
        &mut document,
        Edit::MagicWand {
            flood: Flood::from_point(2.0, 0.0).anti_aliased(false),
            combine: Combine::Union,
        },
    );
    assert_eq!(selection_at(&document, 2, 1), 255);
    assert_eq!(selection_at(&document, 5, 1), 0);
}
