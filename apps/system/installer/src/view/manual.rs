use installer_core::{Content, DiskPlan, Layout, Planned, Slot};
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::installer::Installer;
use crate::partitions::{Command, Field, PartitionDialog, SubvolumeRow, Target};
use crate::view::{STAGE, fields, storage};
use crate::wording;

const DIALOG_WIDTH: f32 = 520.0;

pub(super) fn editor(installer: &Installer) -> impl View {
    let layout = installer.manual_layout();
    let flaws = layout.problems();
    let disks = layout.disks().iter().enumerate().map(|(index, plan)| {
        disk(index, plan, layout)
            .build()
            .keyed(("installer-manual-disk", index))
    });
    column! {
        collapsible(installer.refusal().map(|refusal| {
            fields::notice(MaterialSymbol::ERROR, palette().danger, wording::layout(refusal))
        }))
        .fill_width();
        column_of(disks).gap(Space::ROOMY).fill_width();
        collapsible((!flaws.is_empty()).then(|| {
            column_of(flaws.iter().map(|flaw| {
                fields::notice(MaterialSymbol::WARNING, palette().warning, wording::flaw(flaw))
            }))
            .gap(Space::TIGHT)
            .fill_width()
        }))
        .fill_width();
    }
    .gap(Space::ROOMY)
    .fill_width()
}

fn disk(index: usize, plan: &DiskPlan, layout: &Layout) -> impl View {
    let disk = plan.disk();
    let editable = disk.is_editable();
    let changed = plan.is_changed();
    let actions = menu_button(icon(MaterialSymbol::MORE_VERT), move || {
        let mut items = vec![
            menu_item(tr!("installer.manual.use-whole"))
                .icon(MaterialSymbol::INSTALL_DESKTOP)
                .on_press(move |installer: &mut Installer| {
                    installer.partition(Command::UseWhole { disk: index });
                }),
            menu_item(tr!("installer.manual.wipe"))
                .icon(MaterialSymbol::DELETE_SWEEP)
                .on_press(move |installer: &mut Installer| {
                    installer.partition(Command::Wipe { disk: index });
                }),
        ];
        if changed {
            items.push(
                menu_item(tr!("installer.manual.revert"))
                    .icon(MaterialSymbol::UNDO)
                    .on_press(move |installer: &mut Installer| {
                        installer.partition(Command::Revert { disk: index });
                    }),
            );
        }
        items
    })
    .ghost()
    .icon_only()
    .align_end()
    .enabled(editable)
    .tooltip(tr!("installer.manual.disk-actions"));
    let slots = plan
        .slots()
        .into_iter()
        .map(|slot| slot_row(index, plan, layout, slot));
    column! {
        row! {
            icon(MaterialSymbol::HARD_DRIVE_2).color(palette().text_muted);
            column! {
                text(format!("{} · {}", wording::disk_name(disk), disk.path)).label().medium();
                text(format!(
                    "{} · {}",
                    wording::size(disk.size),
                    wording::table(&disk.table)
                ))
                .caption()
                .muted();
            }
            .gap(Space::TIGHT)
            .grow(1.0);
            (!editable).then(|| badge(tr!("installer.disk.in-use")).tint(palette().warning));
            actions;
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width();
        storage::usage(plan);
        column_of(slots).gap(Space::TIGHT).fill_width();
    }
    .gap(Space::SNUG)
    .fill_width()
}

fn slot_row(disk: usize, plan: &DiskPlan, layout: &Layout, slot: Slot<'_>) -> Element {
    let editable = plan.disk().is_editable();
    match slot {
        Slot::Partition(partition) => partition_row(disk, plan, layout, partition, editable).any(),
        Slot::Free(free) if plan.takes_partitions() && editable => row! {
            icon(MaterialSymbol::CHECK_BOX_OUTLINE_BLANK).color(palette().text_muted);
            text(tr!("installer.manual.free", size = &wording::size(free.length())))
                .muted()
                .grow(1.0);
            button(tr!("installer.manual.create"))
                .secondary()
                .small()
                .on_press(move |installer: &mut Installer| {
                    installer.partition(Command::Create { disk, free });
                });
            button(tr!("installer.manual.install-here"))
                .primary()
                .small()
                .on_press(move |installer: &mut Installer| {
                    installer.partition(Command::InstallHere { disk, free });
                });
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .padding(Space::TIGHT)
        .fill_width()
        .any(),
        Slot::Free(free) => row! {
            icon(MaterialSymbol::CHECK_BOX_OUTLINE_BLANK).color(palette().text_muted);
            text(tr!("installer.manual.free", size = &wording::size(free.length())))
                .muted()
                .grow(1.0);
        }
        .gap(Space::SNUG)
        .padding(Space::TIGHT)
        .fill_width()
        .any(),
    }
}

fn partition_row(
    disk: usize,
    plan: &DiskPlan,
    layout: &Layout,
    partition: &Planned,
    editable: bool,
) -> impl View {
    let number = partition.number;
    let content = match &partition.content {
        Content::Keep { .. } => match &partition.was {
            Some(was) => format!(
                "{} · {}",
                tr!("installer.partition.keep"),
                wording::volume(was)
            ),
            None => tr!("installer.partition.keep").to_string(),
        },
        Content::Format(format) => match format.encrypt {
            true => tr!(
                "installer.manual.formats-encrypted",
                filesystem = format.filesystem.label()
            )
            .to_string(),
            false => tr!(
                "installer.manual.formats",
                filesystem = format.filesystem.label()
            )
            .to_string(),
        },
    };
    let mounts: Vec<String> = partition
        .mount_points()
        .into_iter()
        .map(|(point, _)| point.to_owned())
        .collect();
    let tint = match (partition.is_new(), partition.content.format().is_some()) {
        (true, _) => palette().accent,
        (false, true) => palette().danger,
        (false, false) => palette().text_muted,
    };
    row! {
        icon(match partition.encrypted() {
            true => MaterialSymbol::LOCK,
            false => MaterialSymbol::DATABASE,
        })
        .color(tint);
        column! {
            text(format!(
                "{} · {} · {}",
                partition.short_node(),
                wording::size(partition.extent.length()),
                wording::partition_type(&layout.kind(partition))
            ))
            .label();
            text(match mounts.is_empty() {
                true => content.clone(),
                false => format!("{content} → {}", mounts.join(", ")),
            })
            .caption()
            .color(tint);
        }
        .gap(Space::TIGHT)
        .grow(1.0);
        button(icon(MaterialSymbol::EDIT))
            .ghost()
            .icon_only()
            .small()
            .enabled(editable)
            .on_press(move |installer: &mut Installer| {
                installer.partition(Command::Edit { disk, number });
            })
            .tooltip(tr!("installer.manual.edit"));
        button(icon(MaterialSymbol::DELETE))
            .ghost()
            .icon_only()
            .small()
            .enabled(editable && plan.takes_partitions())
            .on_press(move |installer: &mut Installer| {
                installer.partition(Command::Delete { disk, number });
            })
            .tooltip(tr!("installer.manual.delete"));
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .padding(Space::TIGHT)
    .fill_width()
}

pub(super) fn dialog(layout: &Layout, dialog: &PartitionDialog) -> Vec<Element> {
    let (title, facts) = match dialog.target {
        Target::New { disk, free } => (
            tr!("installer.manual.new-title"),
            tr!(
                "installer.manual.new-facts",
                size = &wording::size(free.length()),
                disk = layout
                    .disks()
                    .get(disk)
                    .map_or("", |plan| plan.disk().name.as_str())
            ),
        ),
        Target::Existing { disk, number } => {
            let node = layout
                .disks()
                .get(disk)
                .and_then(|plan| plan.partition(number))
                .map_or_else(String::new, |partition| partition.node.clone());
            (
                tr!("installer.manual.edit-title", node = &node),
                match &dialog.kept {
                    Some(kept) => wording::partition(kept).into(),
                    None => tr!("installer.manual.new-partition"),
                },
            )
        }
    };
    rikka_widgets::dialog(title, body(dialog))
        .summary(facts)
        .cancel(tr!("installer.action.cancel"), Installer::close_dialog)
        .accept(tr!("installer.action.apply"), Installer::apply_dialog)
        .width(DIALOG_WIDTH)
        .keyed("installer-partition-dialog")
        .centered_on(STAGE)
        .with_scrim()
}

fn body(dialog: &PartitionDialog) -> impl View {
    let issues = dialog.issues();
    let issue_for = |field: Field| {
        issues
            .iter()
            .find(|(at, _)| *at == field)
            .map(|(_, issue)| wording::dialog_issue(issue))
    };
    let kind_index = dialog
        .kinds
        .iter()
        .position(|kind| *kind == dialog.kind)
        .unwrap_or_default();
    let kinds = dialog
        .kinds
        .iter()
        .fold(segmented(kind_index), |control, kind| {
            control.segment(wording::kind(*kind))
        })
        .on_select(|installer: &mut Installer, index: usize| {
            if let Some(dialog) = installer.dialog_mut() {
                dialog.choose_kind(index);
            }
        })
        .fill_width();
    let size = dialog.free().map(|free| {
        fields::labeled(
            tr!("installer.manual.size"),
            text_field(&dialog.size)
                .placeholder(tr!(
                    "installer.manual.size-placeholder",
                    size = &wording::size(free.length())
                ))
                .on_change(|| {})
                .fill_width(),
            issue_for(Field::Size),
        )
    });
    let mount = (dialog.kind.mounts() && !dialog.uses_subvolumes()).then(|| {
        fields::labeled(
            tr!("installer.manual.mount"),
            text_field(&dialog.mount)
                .placeholder(tr!("installer.manual.not-mounted"))
                .on_change(|| {})
                .fill_width(),
            issue_for(Field::Mount),
        )
    });
    let btrfs = dialog.kind.is_btrfs().then(|| {
        column! {
            fields::toggle(
                tr!("installer.manual.subvolumes"),
                None,
                dialog.subvolumes.is_some(),
                |installer: &mut Installer, on: bool| {
                    if let Some(dialog) = installer.dialog_mut() {
                        dialog.use_subvolumes(on);
                    }
                },
            );
            collapsible(dialog.subvolumes.as_ref().map(|rows| subvolumes(rows, &issue_for)))
                .fill_width();
            fields::toggle(
                tr!("installer.manual.compress"),
                None,
                dialog.compress,
                |installer: &mut Installer, on: bool| {
                    if let Some(dialog) = installer.dialog_mut() {
                        dialog.compress = on;
                    }
                },
            );
        }
        .gap(Space::SNUG)
        .fill_width()
    });
    let encrypt = dialog.kind.encrypts().then(|| {
        fields::toggle(
            tr!("installer.manual.encrypt"),
            Some(tr!("installer.manual.encrypt-detail")),
            dialog.encrypt,
            |installer: &mut Installer, on: bool| {
                if let Some(dialog) = installer.dialog_mut() {
                    dialog.encrypt = on;
                }
            },
        )
    });
    column! {
        size;
        fields::labeled(tr!("installer.manual.content"), kinds, None);
        collapsible(mount).fill_width();
        collapsible(btrfs).fill_width();
        collapsible(encrypt).fill_width();
        collapsible(dialog.refusal.as_ref().map(|refusal| {
            fields::notice(MaterialSymbol::ERROR, palette().danger, wording::layout(refusal))
        }))
        .fill_width();
    }
    .gap(Space::NORMAL)
    .fill_width()
}

fn subvolumes(rows: &[SubvolumeRow], issue_for: &impl Fn(Field) -> Option<Label>) -> impl View {
    let lines = rows.iter().enumerate().map(|(index, row)| {
        let problem = issue_for(Field::SubvolumeName(index))
            .or_else(|| issue_for(Field::SubvolumeMount(index)));
        column! {
            row! {
                text_field(&row.name)
                    .placeholder(tr!("installer.manual.subvolume-name"))
                    .on_change(|| {})
                    .grow(1.0);
                text_field(&row.mount)
                    .placeholder(tr!("installer.manual.not-mounted"))
                    .on_change(|| {})
                    .grow(1.0);
                button(icon(MaterialSymbol::REMOVE))
                    .ghost()
                    .icon_only()
                    .small()
                    .on_press(move |installer: &mut Installer| {
                        if let Some(dialog) = installer.dialog_mut() {
                            dialog.remove_subvolume(index);
                        }
                    })
                    .tooltip(tr!("installer.manual.remove-subvolume"));
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center)
            .fill_width();
            collapsible(problem.map(|problem| text(problem).caption().color(palette().danger)))
                .fill_width();
        }
        .gap(Space::TIGHT)
        .fill_width()
    });
    column! {
        column_of(lines).gap(Space::TIGHT).fill_width();
        button(tr!("installer.manual.add-subvolume"))
            .ghost()
            .small()
            .on_press(|installer: &mut Installer| {
                if let Some(dialog) = installer.dialog_mut() {
                    dialog.add_subvolume();
                }
            });
    }
    .gap(Space::SNUG)
    .fill_width()
}
