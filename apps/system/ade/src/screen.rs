#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Screen {
    #[default]
    Work,
    Settings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Page {
    Welcome,
    Trust,
    Project,
    Settings,
}

impl Page {
    pub(crate) fn at(self) -> usize {
        match self {
            Page::Welcome => 0,
            Page::Trust => 1,
            Page::Project => 2,
            Page::Settings => 3,
        }
    }
}
