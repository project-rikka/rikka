use std::collections::BTreeSet;

use rikka_compositor_input::{DeviceId, Switch};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Posture {
    pub(crate) lid_closed: bool,
    pub(crate) tablet_mode: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum SwitchSource {
    Device(DeviceId),
    Injected,
}

#[derive(Debug, Default)]
pub(crate) struct Chassis {
    lids_closed: BTreeSet<SwitchSource>,
    tablets: BTreeSet<SwitchSource>,
}

impl Chassis {
    pub(crate) fn posture(&self) -> Posture {
        Posture {
            lid_closed: !self.lids_closed.is_empty(),
            tablet_mode: !self.tablets.is_empty(),
        }
    }

    pub(crate) fn switched(&mut self, source: SwitchSource, switch: Switch, on: bool) {
        let held = match switch {
            Switch::Lid => &mut self.lids_closed,
            Switch::TabletMode => &mut self.tablets,
        };
        match on {
            true => held.insert(source),
            false => held.remove(&source),
        };
    }

    pub(crate) fn forget(&mut self, device: DeviceId) {
        let source = SwitchSource::Device(device);
        self.lids_closed.remove(&source);
        self.tablets.remove(&source);
    }
}
