use rikka_seam::{Event, Version};

use crate::protocol::Protocol;

pub const PROTOCOL: Protocol = Protocol::new("rikka.screen-keyboard", Version::new(1, 0));
pub const CAPABILITY: &str = PROTOCOL.capability();
pub const VERSION: Version = PROTOCOL.version();

pub const WANTED: &str = "wanted";
pub const CHANGED: &str = "changed";

#[must_use]
pub fn changed(event: &Event) -> Option<bool> {
    PROTOCOL.decode_event(event, CHANGED)
}
