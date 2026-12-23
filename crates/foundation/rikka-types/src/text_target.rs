use crate::Rect;

/// Where typed text goes, as an input method needs to know it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextTarget {
    pub caret: Rect,
    /// The input method must not remember what is typed.
    pub sensitive: bool,
    /// Changes when the text being composed was given up, so that the input method starts anew.
    pub session: u32,
}

impl TextTarget {
    #[must_use]
    pub fn at(caret: Rect) -> TextTarget {
        TextTarget {
            caret,
            sensitive: false,
            session: 0,
        }
    }
}
