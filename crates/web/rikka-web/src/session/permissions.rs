use rikka_engine_protocol::messages::permission_answer::Decision;
use rikka_engine_protocol::messages::{PermissionAnswer, PermissionRequest as WireRequest, answer};

use crate::runtime::requests::{Pending, RequestId};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WantedPermission {
    pub name: String,
    pub description: String,
}

#[derive(Debug)]
pub struct PermissionRequest {
    pub origin: String,
    pub embedding_origin: String,
    pub permissions: Vec<WantedPermission>,
    pending: Pending,
}

impl PermissionRequest {
    pub(crate) fn new(request: WireRequest, pending: Pending) -> PermissionRequest {
        PermissionRequest {
            origin: request.origin,
            embedding_origin: request.embedding_origin,
            permissions: request
                .permissions
                .into_iter()
                .map(|wanted| WantedPermission {
                    name: wanted.name,
                    description: wanted.description,
                })
                .collect(),
            pending,
        }
    }

    #[must_use]
    pub fn id(&self) -> RequestId {
        self.pending.id()
    }

    pub fn allow(self) {
        self.decide(Decision::Allow);
    }

    pub fn allow_once(self) {
        self.decide(Decision::AllowOnce);
    }

    pub fn block(self) {
        self.decide(Decision::Block);
    }

    pub fn dismiss(self) {
        drop(self);
    }

    fn decide(self, decision: Decision) {
        self.pending
            .answer(answer::Content::Permission(PermissionAnswer {
                decision: decision.into(),
            }));
    }
}
