use std::sync::Arc;

use rikka_engine_protocol::messages::{Answer, answer, to_engine};

use crate::runtime::gate::Gate;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RequestId(pub(crate) u32);

#[derive(Debug)]
pub(crate) struct Pending {
    id: RequestId,
    gate: Arc<Gate>,
    answered: bool,
}

impl Pending {
    pub(crate) fn new(id: u32, gate: &Arc<Gate>) -> Pending {
        Pending {
            id: RequestId(id),
            gate: Arc::clone(gate),
            answered: false,
        }
    }

    pub(crate) fn id(&self) -> RequestId {
        self.id
    }

    pub(crate) fn answer(mut self, content: answer::Content) {
        self.send(Some(content));
    }

    fn send(&mut self, content: Option<answer::Content>) {
        self.answered = true;
        self.gate.send(to_engine::Message::Answer(Answer {
            request: self.id.0,
            content,
        }));
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        if !self.answered {
            self.send(None);
        }
    }
}
