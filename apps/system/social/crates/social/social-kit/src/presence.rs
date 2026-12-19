#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Unread {
    pub count: u32,
    pub mentions: u32,
}

impl Unread {
    #[must_use]
    pub fn is_empty(self) -> bool {
        self.count == 0 && self.mentions == 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Connection {
    Linked,
    Connecting,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Presence {
    pub account: Option<String>,
    pub name: String,
    pub picture: Option<String>,
    pub unread: Unread,
    pub connection: Connection,
}
