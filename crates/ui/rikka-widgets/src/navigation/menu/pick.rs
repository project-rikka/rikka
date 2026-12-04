use rikka_types::{Point, PointerButton};
use rikka_ui::DRAG_SLOP;

#[derive(Debug, Default)]
pub(crate) struct Pick {
    armed: bool,
    from: Option<Point>,
    travelled: bool,
}

impl Pick {
    pub(crate) fn held_from(at: Point) -> Pick {
        Pick {
            from: Some(at),
            ..Pick::default()
        }
    }

    pub(crate) fn arms(button: PointerButton) -> bool {
        matches!(button, PointerButton::Primary | PointerButton::Secondary)
    }

    pub(crate) fn press(&mut self) {
        self.armed = true;
    }

    pub(crate) fn is_armed(&self) -> bool {
        self.armed
    }

    pub(crate) fn moved(&mut self, to: Point) {
        let from = *self.from.get_or_insert(to);
        self.travelled |= to.distance(from) > DRAG_SLOP;
    }

    pub(crate) fn release(&mut self) -> bool {
        let chooses = self.armed || self.travelled;
        *self = Pick::default();
        chooses
    }

    pub(crate) fn cancel(&mut self) {
        *self = Pick::default();
    }
}
