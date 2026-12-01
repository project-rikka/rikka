use std::os::fd::OwnedFd;

use crate::display::DeviceRect;
use crate::packet::{wire_messages, wire_struct};

pub type BufferId = u32;

wire_struct! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct Format {
        pub fourcc: u32,
        pub modifier: u64,
    }
}

wire_struct! {
    #[derive(Debug)]
    pub struct Plane {
        pub fd: OwnedFd,
        pub offset: u32,
        pub stride: u32,
    }
}

wire_messages! {
    #[derive(Debug)]
    pub enum EmbedderMessage {
        Formats = 1 { formats: Vec<Format> },
        Released = 2 { buffer: BufferId },
    }
}

wire_messages! {
    #[derive(Debug)]
    pub enum GeckoMessage {
        Dmabuf = 1 {
            buffer: BufferId,
            width: u32,
            height: u32,
            format: Format,
            planes: Vec<Plane>,
        },
        Shm = 2 { buffer: BufferId, width: u32, height: u32, stride: u32, memory: OwnedFd },
        Present = 3 { buffer: BufferId, damage: Vec<DeviceRect>, fence: Option<OwnedFd> },
        Destroy = 4 { buffer: BufferId },
    }
}
