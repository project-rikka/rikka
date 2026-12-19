use rikka_wayland_client::zwp_linux_dmabuf_feedback_v1::{self, ZwpLinuxDmabufFeedbackV1};
use rikka_wayland_client::zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1;
use rustix::fs::{Dev, major, minor};

use crate::display::Display;
use crate::error::Result;

const DEFAULT_FEEDBACK_SINCE: u32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeviceNumber {
    pub major: u32,
    pub minor: u32,
}

impl DeviceNumber {
    #[must_use]
    pub fn from_wire(bytes: &[u8]) -> Option<DeviceNumber> {
        let device = Dev::from_ne_bytes(bytes.try_into().ok()?);
        Some(DeviceNumber {
            major: major(device),
            minor: minor(device),
        })
    }
}

pub fn main_device(display: &Display) -> Result<Option<DeviceNumber>> {
    let mut event_loop = display.event_loop::<Option<DeviceNumber>>();
    event_loop.on::<ZwpLinuxDmabufFeedbackV1>(|main, _, event| {
        if let zwp_linux_dmabuf_feedback_v1::Event::MainDevice { device } = event {
            *main = DeviceNumber::from_wire(&device);
        }
    });
    let Some(factory) = display.bind_optional_on::<ZwpLinuxDmabufV1>(
        &event_loop.route(),
        DEFAULT_FEEDBACK_SINCE..=DEFAULT_FEEDBACK_SINCE,
    ) else {
        return Ok(None);
    };
    let feedback = factory.get_default_feedback();
    let mut main = None;
    let answered = event_loop.roundtrip(&mut main);
    feedback.destroy();
    factory.destroy();
    answered?;
    display.flush()?;
    Ok(main)
}
