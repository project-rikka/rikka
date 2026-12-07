use crate::state::{Action, Display, Keyboard};

#[derive(Clone, Debug)]
pub(crate) enum Event {
    Displays(Vec<Display>),
    Level {
        id: String,
        level: f32,
    },
    Keyboard(Option<Keyboard>),
    Answered {
        action: Action,
        error: Option<String>,
    },
}
