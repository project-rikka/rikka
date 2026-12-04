use installer_core::{Extent, Layout, LayoutError, Slot};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Row {
    Disk(usize),
    Slot { disk: usize, slot: usize },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    Create { disk: usize, free: Extent },
    InstallHere { disk: usize, free: Extent },
    Edit { disk: usize, number: u32 },
    Delete { disk: usize, number: u32 },
    UseWhole { disk: usize },
    Wipe { disk: usize },
    Revert { disk: usize },
}

impl Command {
    #[must_use]
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Create { .. } => "New partition…",
            Self::InstallHere { .. } => "Install Rikka in this free space (btrfs)",
            Self::Edit { .. } => "Edit…",
            Self::Delete { .. } => "Delete",
            Self::UseWhole { .. } => "Use the whole disk for Rikka (btrfs; erases it)",
            Self::Wipe { .. } => "New empty partition table (erases it)",
            Self::Revert { .. } => "Undo every change to this disk",
        }
    }
}

#[must_use]
pub(crate) fn rows(layout: &Layout) -> Vec<Row> {
    layout
        .disks()
        .iter()
        .enumerate()
        .flat_map(|(disk, plan)| {
            std::iter::once(Row::Disk(disk))
                .chain((0..plan.slots().len()).map(move |slot| Row::Slot { disk, slot }))
        })
        .collect()
}

pub(crate) struct Offer {
    pub(crate) title: String,
    pub(crate) commands: Vec<Command>,
    pub(crate) refusal: Option<String>,
}

#[must_use]
pub(crate) fn offer(layout: &Layout, row: Row) -> Offer {
    let disk = match row {
        Row::Disk(disk) | Row::Slot { disk, .. } => disk,
    };
    let plan = &layout.disks()[disk];
    let name = plan.disk().name.clone();
    if !plan.disk().is_editable() {
        return Offer {
            title: plan.disk().name.clone(),
            commands: Vec::new(),
            refusal: Some(LayoutError::Busy { disk: name }.to_string()),
        };
    }

    match row {
        Row::Disk(_) => {
            let mut commands = vec![Command::UseWhole { disk }, Command::Wipe { disk }];
            if plan.is_changed() {
                commands.push(Command::Revert { disk });
            }
            Offer {
                title: format!("{name} ({})", plan.disk().size),
                commands,
                refusal: None,
            }
        }
        Row::Slot { slot, .. } => match plan.slots().get(slot) {
            Some(Slot::Free(free)) if plan.takes_partitions() => Offer {
                title: format!("Free space on {name} ({})", free.length()),
                commands: vec![
                    Command::Create { disk, free: *free },
                    Command::InstallHere { disk, free: *free },
                ],
                refusal: None,
            },
            Some(Slot::Free(_)) => Offer {
                title: name.clone(),
                commands: vec![Command::Wipe { disk }],
                refusal: Some(format!(
                    "{name} has an {} partition table; Rikka installs on GPT.",
                    plan.disk().table.label()
                )),
            },
            Some(Slot::Partition(partition)) => {
                let mut commands = vec![Command::Edit {
                    disk,
                    number: partition.number,
                }];
                if plan.takes_partitions() {
                    commands.push(Command::Delete {
                        disk,
                        number: partition.number,
                    });
                }
                Offer {
                    title: format!("{} ({})", partition.node, partition.extent.length()),
                    commands,
                    refusal: None,
                }
            }
            None => Offer {
                title: name,
                commands: Vec::new(),
                refusal: None,
            },
        },
    }
}

#[must_use]
pub(crate) fn partition_at(layout: &Layout, row: Row) -> Option<(usize, u32)> {
    let Row::Slot { disk, slot } = row else {
        return None;
    };
    let plan = layout.disks().get(disk)?;
    match plan.slots().get(slot)? {
        Slot::Partition(partition) if plan.disk().is_editable() && plan.takes_partitions() => {
            Some((disk, partition.number))
        }
        _ => None,
    }
}
