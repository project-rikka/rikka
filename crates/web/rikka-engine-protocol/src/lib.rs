pub mod memory;
pub mod messages {
    include!(concat!(env!("OUT_DIR"), "/messages.rs"));
}
mod packet;
mod socket;

pub use packet::{MAX_BODY, MAX_DESCRIPTORS, Packet, PacketError};
pub use socket::{Inbox, Queue, Receipt, pair};

pub const SOCKET_VARIABLE: &str = "RIKKA_ENGINE_SOCKET";
pub const RENDER_NODE_VARIABLE: &str = "RIKKA_ENGINE_RENDER_NODE";
pub const FORMATS_VARIABLE: &str = "RIKKA_ENGINE_FORMATS";
