use installer_core::{
    Disk, DiskKind, DiskPlan, Filesystem, Method, PartitionType, Slot, Storage, Topic,
};
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::installer::Installer;
use crate::view::{fields, manual};
use crate::wording;

const BAR_HEIGHT: f32 = 18.0;
const SLIVER: f32 = 4.0;

pub(super) fn page(installer: &Installer) -> impl View {
    let storage = &installer.answers().storage;
    let method = storage.method;
    let body = match method {
        Method::Manual => motion::swap("manual", manual::editor(installer)),
        Method::Erase | Method::Alongside => motion::swap(
            ("automatic", method == Method::Erase),
            automatic(installer, storage),
        ),
    };
    scrollable(
        column! {
            fields::labeled(
                tr!("installer.storage.method"),
                Method::ALL
                    .iter()
                    .fold(
                        segmented(Method::ALL.iter().position(|chosen| *chosen == method).unwrap_or_default())
                            .labelled(),
                        |control, method| control.segment(wording::method(*method)),
                    )
                    .on_select(|installer: &mut Installer, index: usize| {
                        if let Some(method) = Method::ALL.get(index) {
                            installer.choose_method(*method);
                        }
                    })
                    .fill_width(),
                None,
            )
            .fill_width();
            body;
            security(installer, storage);
        }
        .gap(Space::ROOMY)
        .fill_width(),
    )
    .fill()
}

fn automatic(installer: &Installer, storage: &Storage) -> impl View {
    let disks = storage.disks().map(|disk| disk_tile(disk, storage));
    column! {
        fields::labeled(
            tr!("installer.storage.disk"),
            column_of(disks).gap(Space::SNUG).fill_width(),
            fields::problem(installer, Topic::Disk),
        )
        .fill_width();
        preview(storage);
        fields::labeled(
            tr!("installer.storage.filesystem"),
            Filesystem::ROOT
                .iter()
                .fold(
                    segmented(
                        Filesystem::ROOT
                            .iter()
                            .position(|filesystem| *filesystem == storage.filesystem)
                            .unwrap_or_default(),
                    ),
                    |control, filesystem| control.segment(filesystem.label()),
                )
                .on_select(|installer: &mut Installer, index: usize| {
                    if let Some(filesystem) = Filesystem::ROOT.get(index) {
                        installer.choose_filesystem(*filesystem);
                    }
                })
                .width(Length::px(fields::FIELD_WIDTH)),
            None,
        );
    }
    .gap(Space::ROOMY)
    .fill_width()
}

fn disk_tile(disk: &Disk, storage: &Storage) -> Element {
    let mut facts = vec![
        wording::size(disk.size),
        wording::disk_kind(disk.kind).to_string(),
        wording::table(&disk.table).to_string(),
    ];
    if disk
        .partitions
        .iter()
        .any(|partition| partition.kind == PartitionType::MicrosoftData)
    {
        facts.push(tr!("installer.disk.windows").to_string());
    }
    if !disk.is_editable() {
        facts.push(tr!("installer.disk.in-use").to_string());
    }
    let symbol = match disk.kind {
        DiskKind::Removable => MaterialSymbol::USB,
        DiskKind::Rotational => MaterialSymbol::HARD_DRIVE,
        _ => MaterialSymbol::HARD_DRIVE_2,
    };
    let title: Label = format!("{} · {}", wording::disk_name(disk), disk.name).into();
    let chosen = storage.target.as_deref() == Some(disk.path.as_str());
    match disk.is_editable() {
        true => {
            let path = disk.path.clone();
            fields::option(
                chosen,
                symbol,
                title,
                facts.join(" · ").into(),
                move |installer: &mut Installer| {
                    installer.choose_disk(path.clone());
                },
            )
            .any()
        }
        false => fields::unavailable_option(symbol, title, facts.join(" · ").into()).any(),
    }
}

fn preview(storage: &Storage) -> impl View {
    let content = match storage.layout() {
        Ok(layout) => {
            let target = storage.target.as_deref();
            layout
                .disks()
                .iter()
                .find(|plan| Some(plan.disk().path.as_str()) == target)
                .map(|plan| {
                    let erases = storage.method == Method::Erase;
                    column! {
                        usage(plan);
                        fields::notice(
                            match erases {
                                true => MaterialSymbol::WARNING,
                                false => MaterialSymbol::CHECK_CIRCLE,
                            },
                            match erases {
                                true => palette().danger,
                                false => palette().success,
                            },
                            match erases {
                                true => tr!(
                                    "installer.storage.erases",
                                    disk = &wording::disk_name(plan.disk()),
                                    size = &wording::size(plan.disk().size)
                                ),
                                false => tr!(
                                    "installer.storage.keeps",
                                    size = &wording::size(rooted(plan))
                                ),
                            },
                        );
                    }
                    .gap(Space::SNUG)
                    .fill_width()
                    .any()
                })
        }
        Err(error) if storage.method == Method::Alongside => Some(
            column! {
                fields::notice(MaterialSymbol::INFO, palette().warning, wording::layout(&error));
                text(tr!("installer.storage.make-room")).caption().muted();
            }
            .gap(Space::SNUG)
            .fill_width()
            .any(),
        ),
        Err(_) => None,
    };
    collapsible(content).fill_width()
}

fn rooted(plan: &DiskPlan) -> installer_core::ByteSize {
    installer_core::ByteSize(
        plan.created()
            .iter()
            .map(|partition| partition.extent.size)
            .sum(),
    )
}

pub(super) fn usage(plan: &DiskPlan) -> impl View {
    let total = plan.disk().size.bytes().max(1) as f32;
    let segments = plan.slots().into_iter().map(|slot| {
        let (size, fill, border) = match slot {
            Slot::Partition(partition) => {
                let fill = match (partition.is_new(), partition.encrypted()) {
                    (true, true) => palette().success,
                    (true, false) => palette().accent,
                    (false, _) => palette().outline,
                };
                (partition.extent.size, fill, palette().outline)
            }
            Slot::Free(free) => (free.size, Color::TRANSPARENT, palette().outline),
        };
        container(spacer())
            .background(fill)
            .border(1.0, border)
            .radius(Corner::Detail)
            .height(Length::px(BAR_HEIGHT))
            .width(Length::portion(size as f32 / total))
            .min_width(Length::px(SLIVER))
            .animate(Motion::Standard)
    });
    column! {
        row_of(segments).gap(Space::TIGHT).fill_width();
        row! {
            legend(palette().accent, tr!("installer.storage.legend-new"));
            legend(palette().outline, tr!("installer.storage.legend-kept"));
            legend(Color::TRANSPARENT, tr!("installer.storage.legend-free"));
        }
        .gap(Space::NORMAL);
    }
    .gap(Space::TIGHT)
    .fill_width()
}

fn legend(color: Color, label: Label) -> impl View {
    row! {
        container(spacer())
            .background(color)
            .border(1.0, palette().outline)
            .radius(Corner::Detail)
            .size(Length::px(10.0), Length::px(10.0));
        text(label).caption().muted();
    }
    .gap(Space::TIGHT)
    .align_items(Align::Center)
}

fn security(installer: &Installer, storage: &Storage) -> impl View {
    let forms = installer.forms();
    let automatic = storage.method != Method::Manual;
    let passphrase = storage.encrypts().then(|| {
        row! {
            fields::labeled(
                tr!("installer.storage.passphrase"),
                fields::secret_input(installer, &forms.passphrase).fill_width(),
                fields::problem(installer, Topic::Passphrase),
            )
            .grow(1.0);
            fields::labeled(
                tr!("installer.storage.confirm"),
                fields::secret_input(installer, &forms.passphrase_confirm)
                    .trailing(fields::reveal(installer))
                    .fill_width(),
                fields::problem(installer, Topic::PassphraseConfirm),
            )
            .grow(1.0);
        }
        .gap(Space::SNUG)
        .align_items(Align::Start)
        .fill_width()
    });
    column! {
        automatic.then(|| {
            fields::toggle(
                tr!("installer.storage.encrypt"),
                Some(tr!("installer.storage.encrypt-detail")),
                storage.encrypt,
                Installer::encrypt,
            )
        });
        collapsible(passphrase).fill_width();
        fields::toggle(
            tr!("installer.storage.zram"),
            Some(tr!("installer.storage.zram-detail", percent = Storage::ZRAM_PERCENT)),
            storage.zram,
            Installer::zram,
        );
    }
    .gap(Space::NORMAL)
    .fill_width()
}
