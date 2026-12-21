use std::collections::HashMap;
use std::sync::Arc;

use files_drives::{Availability, DiskId, Target, VolumeId};
use files_format::{FileSystem, Scheme};
use rikka_app::prelude::*;
use rikka_ui::TextDocument;

use crate::browsing::Browsing;
use crate::devices::{Command, Kind, Outcome};
use crate::window::dialog::{FormatStage, Formatting};
use crate::window::{Dialog, WindowState};
use crate::wording;

impl WindowState {
    pub(super) fn show_volume_format(&mut self, id: &VolumeId) {
        let Some(volume) = self.services.volume(id) else {
            return;
        };
        self.show_format(Sheet {
            target: Target::Volume(volume.raw.clone()),
            name: wording::volume(&volume),
            capacity: volume.size,
            sector: volume.sector,
            current: volume.filesystem().and_then(FileSystem::from_udisks),
            label: volume.label.unwrap_or_default(),
        });
    }

    pub(super) fn show_disk_format(&mut self, id: &DiskId) {
        let Some(disk) = self.services.disk(id) else {
            return;
        };
        self.show_format(Sheet {
            target: Target::Disk {
                id: id.clone(),
                scheme: Scheme::suggested(disk.size, disk.sector),
            },
            name: wording::disk(&disk),
            capacity: disk.size,
            sector: disk.sector,
            current: None,
            label: disk.label.unwrap_or_default(),
        });
    }

    fn show_format(&mut self, sheet: Sheet) {
        let offers: Vec<FileSystem> = FileSystem::ALL
            .into_iter()
            .filter(|filesystem| filesystem.fits(sheet.capacity, sheet.sector))
            .collect();
        if offers.is_empty() {
            self.fail(wording::too_small_to_format());
            return;
        }
        let suggested = FileSystem::suggested(sheet.capacity, sheet.sector, sheet.current);
        let filesystem = if offers.contains(&suggested) {
            suggested
        } else {
            offers[0]
        };
        self.dialog.show(Dialog::Format(Formatting {
            target: sheet.target,
            name: sheet.name,
            capacity: sheet.capacity,
            sector: sheet.sector,
            label: TextDocument::new(filesystem.fit_label(&sheet.label)),
            offers: offers.clone(),
            missing: HashMap::new(),
            filesystem,
            cluster: None,
            quick: true,
            stage: FormatStage::Choosing,
        }));
        let drives = Arc::clone(&self.services.drives);
        spawn_blocking(
            move || {
                offers
                    .into_iter()
                    .filter_map(|filesystem| match drives.can_format(filesystem) {
                        Ok(Availability::Ready) => None,
                        Ok(Availability::Missing { utility }) => Some((filesystem, utility)),
                        Err(error) => {
                            tracing::warn!(%error, filesystem = filesystem.name(), "cannot ask udisks2 about formatting");
                            None
                        }
                    })
                    .collect::<HashMap<_, _>>()
            },
            |window: &mut WindowState, missing: HashMap<FileSystem, String>| {
                if let Some(Dialog::Format(sheet)) = window.dialog.showing_mut() {
                    sheet.missing = missing;
                }
            },
        );
    }

    pub(crate) fn format_filesystem(&mut self, index: usize) {
        self.edit_format(|sheet| {
            if let Some(filesystem) = sheet.offers.get(index) {
                sheet.filesystem = *filesystem;
                sheet.cluster = None;
            }
        });
    }

    pub(crate) fn format_cluster(&mut self, index: usize) {
        self.edit_format(|sheet| {
            sheet.cluster = index
                .checked_sub(1)
                .and_then(|chosen| sheet.clusters().get(chosen).copied());
        });
    }

    pub(crate) fn format_scheme(&mut self, index: usize) {
        self.edit_format(|sheet| {
            let chosen = sheet.schemes().get(index).copied();
            if let (Target::Disk { scheme, .. }, Some(chosen)) = (&mut sheet.target, chosen) {
                *scheme = chosen;
            }
        });
    }

    pub(crate) fn format_quick(&mut self, quick: bool) {
        self.edit_format(|sheet| sheet.quick = quick);
    }

    pub(crate) fn format_back(&mut self) {
        motion::reshape();
        self.edit_format(|sheet| sheet.stage = FormatStage::Choosing);
    }

    pub(super) fn advance_format(&mut self) {
        let Some(Dialog::Format(sheet)) = self.dialog.showing_mut() else {
            return;
        };
        motion::reshape();
        match sheet.stage {
            FormatStage::Choosing if sheet.request().is_some() => {
                sheet.stage = FormatStage::Confirming;
            }
            FormatStage::Confirming => {
                let Some(request) = sheet.request() else {
                    return;
                };
                sheet.stage = FormatStage::Running;
                self.devices.run(Command::Format(request));
            }
            FormatStage::Finished | FormatStage::Failed(_) => self.dialog.dismiss(),
            FormatStage::Choosing | FormatStage::Running => {}
        }
    }

    pub(super) fn format_running(&self) -> bool {
        matches!(
            self.dialog.showing(),
            Some(Dialog::Format(sheet)) if sheet.stage == FormatStage::Running
        )
    }

    pub(super) fn format_finished(&mut self, outcome: &Outcome) -> bool {
        if outcome.kind != Kind::Format {
            return false;
        }
        let Some(Dialog::Format(sheet)) = self.dialog.showing_mut() else {
            return false;
        };
        if outcome.subject.block() != Some(sheet.target.block())
            || sheet.stage != FormatStage::Running
        {
            return false;
        }
        motion::reshape();
        sheet.stage = match &outcome.failure {
            None => FormatStage::Finished,
            Some(error) => FormatStage::Failed(wording::device(error)),
        };
        true
    }

    fn edit_format(&mut self, edit: impl FnOnce(&mut Formatting)) {
        if let Some(Dialog::Format(sheet)) = self.dialog.showing_mut() {
            edit(sheet);
        }
    }
}

struct Sheet {
    target: Target,
    name: String,
    capacity: u64,
    sector: u32,
    current: Option<FileSystem>,
    label: String,
}
