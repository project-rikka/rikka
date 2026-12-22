use rikka_types::Rect;

pub(crate) const TOUCH: f32 = 1.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Sides {
    pub(crate) left: bool,
    pub(crate) top: bool,
    pub(crate) right: bool,
    pub(crate) bottom: bool,
}

impl Sides {
    pub(crate) fn touching(pane: Rect, around: Rect) -> Sides {
        Sides {
            left: pane.min_x() <= around.min_x() + TOUCH,
            top: pane.min_y() <= around.min_y() + TOUCH,
            right: pane.max_x() >= around.max_x() - TOUCH,
            bottom: pane.max_y() >= around.max_y() - TOUCH,
        }
    }

    pub(crate) fn docked(pane: Rect, screen: Rect) -> Sides {
        let touching = Sides::touching(pane, screen);
        let spans = (touching.left && touching.right) || (touching.top && touching.bottom);
        match spans {
            true => touching,
            false => Sides::default(),
        }
    }

    pub(crate) fn stretch(self, pane: Rect, by: f32) -> Rect {
        let past = |stretched: bool| if stretched { by } else { 0.0 };
        let (left, top) = (past(self.left), past(self.top));
        Rect::new(
            pane.min_x() - left,
            pane.min_y() - top,
            pane.width() + left + past(self.right),
            pane.height() + top + past(self.bottom),
        )
    }
}
