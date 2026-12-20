use crate::action::{Action, PowerCapabilities};
use crate::holders::Holder;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Event {
    Started(PowerCapabilities),
    Answered {
        action: Action,
        error: Option<String>,
    },
    Held(Vec<Holder>),
}
