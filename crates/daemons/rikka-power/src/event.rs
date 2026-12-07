use crate::action::{Action, PowerCapabilities};

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Event {
    Started(PowerCapabilities),
    Answered {
        action: Action,
        error: Option<String>,
    },
}
