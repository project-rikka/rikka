use super::Hardware;
use super::machine::{Description, VOLUME, interface};
use super::tree::{Behind, Device, Interface, ROOT};
use crate::drives::Drive;
use crate::subsystem::Presence;

fn id_of(drive: &Drive) -> String {
    let name = drive.name.trim_start_matches("Volume");
    format!("STORAGE\\Volume\\{name}#0000000000100000")
}

fn device(drive: &Drive) -> Device {
    let behind = drive.disk().map_or(Behind::Nothing, Behind::Disk);
    Description {
        id: id_of(drive),
        parent: ROOT.to_owned(),
        class: VOLUME,
        name: "Volume".to_owned(),
        maker: "Microsoft".to_owned(),
        service: "volume",
        hardware_ids: vec!["STORAGE\\Volume".to_owned()],
    }
    .device(vec![Interface::leading_to(interface::VOLUME, behind)])
}

impl Hardware {
    pub(crate) fn volume_changed(&self, drive: &Drive, presence: Presence) {
        match presence {
            Presence::Arrived => self.arrive(&[device(drive)]),
            Presence::Left => self.leave(&[id_of(drive)]),
        }
    }
}
