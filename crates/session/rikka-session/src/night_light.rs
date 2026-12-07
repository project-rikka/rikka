use futures_util::Stream;
use rikka_seam::{SeamClient, Version};
use serde::{Deserialize, Serialize};

use crate::protocol::Protocol;

pub const PROTOCOL: Protocol = Protocol::new("rikka.night-light", Version::new(1, 0));
pub const CAPABILITY: &str = PROTOCOL.capability();
pub const VERSION: Version = PROTOCOL.version();

pub const STATE: &str = "state";
pub const CHANGED: &str = "changed";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct Status {
    pub kelvin: u32,
    pub night: Option<Night>,
    pub awaiting_location: bool,
    pub untinted: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct Night {
    pub starts: i64,
    pub ends: i64,
}

pub fn statuses(seam: &SeamClient) -> impl Stream<Item = Status> + Send + 'static {
    PROTOCOL.states(seam, CHANGED, STATE)
}
