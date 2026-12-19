use std::sync::Arc;

use crate::id::ListId;
use crate::user::User;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct List {
    pub id: ListId,
    pub name: String,
    pub description: String,
    pub members: Option<u64>,
    pub subscribers: Option<u64>,
    pub private: bool,
    pub owner: Option<Arc<User>>,
    pub banner: Option<String>,
    pub following: bool,
    pub pinned: bool,
}

impl List {
    #[must_use]
    pub fn new(id: ListId, name: impl Into<String>) -> List {
        List {
            id,
            name: name.into(),
            description: String::new(),
            members: None,
            subscribers: None,
            private: false,
            owner: None,
            banner: None,
            following: false,
            pinned: false,
        }
    }
}
