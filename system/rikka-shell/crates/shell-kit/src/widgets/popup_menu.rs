use rikka_types::Point;
use rikka_ui::{AnchorEdge, Element, Handler, IntoHandler, Styled, View, is_exiting};
use rikka_widgets::{MenuItem, column, menu};

use crate::AimTarget;
use crate::widgets::popover::Origin;
use crate::widgets::scrim;

#[derive(Debug)]
pub struct PopupMenu {
    items: Vec<MenuItem>,
    standing: Origin,
    on_dismiss: Handler,
    on_reopen: Option<Handler<(Point,)>>,
}

#[must_use]
pub fn popup_menu<Marker>(
    items: impl IntoIterator<Item = MenuItem>,
    on_dismiss: impl IntoHandler<(), (), Marker>,
) -> PopupMenu {
    PopupMenu {
        items: items.into_iter().collect(),
        standing: Origin::Centre,
        on_dismiss: on_dismiss.into_handler(),
        on_reopen: None,
    }
}

impl PopupMenu {
    #[must_use]
    pub fn beside(mut self, sighted: Option<AimTarget>) -> Self {
        self.standing = match sighted {
            Some(AimTarget::Pointer(at)) => Origin::Point(at),
            Some(AimTarget::Caret(rect)) => Origin::Mark(rect),
            None => Origin::Centre,
        };
        self
    }

    #[must_use]
    pub fn opening(mut self, at: Point, toward: AnchorEdge) -> Self {
        self.standing = Origin::Pointer(at, toward);
        self
    }

    #[must_use]
    pub fn on_reopen<Marker>(mut self, on_reopen: impl IntoHandler<(Point,), (), Marker>) -> Self {
        self.on_reopen = Some(on_reopen.into_handler());
        self
    }
}

impl View for PopupMenu {
    fn build(self) -> Element {
        let PopupMenu {
            items,
            standing,
            on_dismiss,
            on_reopen,
        } = self;
        let (target, anchor) = standing.place();
        let panel = (!is_exiting()).then(|| {
            menu()
                .items(items)
                .on_dismiss(on_dismiss.clone())
                .build()
                .anchored(anchor)
        });
        let scrim = scrim(
            column! {
                target;
                panel
            }
            .fill(),
            on_dismiss,
        );
        match on_reopen {
            Some(on_reopen) => scrim.on_secondary_press(on_reopen).build(),
            None => scrim.build(),
        }
    }
}
