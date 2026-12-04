use crate::display::Display;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Status {
    open: Option<Display>,
    streamed: bool,
    windows: bool,
}

impl Status {
    pub(crate) fn open(display: Display, streamed: bool, windows: bool) -> Status {
        Status {
            open: Some(display),
            streamed,
            windows,
        }
    }

    #[must_use]
    pub fn display(self) -> Option<Display> {
        self.open
    }

    #[must_use]
    pub fn is_open(self) -> bool {
        self.open.is_some()
    }

    #[must_use]
    pub fn is_visible(self) -> bool {
        self.is_open() && self.streamed && self.windows
    }
}
