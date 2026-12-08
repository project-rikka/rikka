use installer_core::{GpuVendor, NvidiaDriver, Topic};
use installer_sys::Blocker;
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::installer::Installer;
use crate::view::fields;
use crate::wording;

pub(super) fn page(installer: &Installer) -> impl View {
    let answers = installer.answers();
    let driver = answers.nvidia_driver();
    let gpus = answers.gpus.iter().map(|gpu| {
        let with = match gpu.vendor {
            GpuVendor::Nvidia => match driver {
                Some(NvidiaDriver::Open) => tr!("installer.system.nvidia-open"),
                Some(NvidiaDriver::Legacy) => tr!("installer.system.nvidia-legacy"),
                None => tr!("installer.system.nouveau"),
            },
            GpuVendor::Intel => tr!("installer.system.intel"),
            GpuVendor::Amd | GpuVendor::Other => tr!("installer.system.mesa"),
        };
        row! {
            icon(MaterialSymbol::MEMORY).color(palette().text_muted);
            column! {
                text(gpu.model.as_str()).label();
                text(with).caption().muted();
            }
            .gap(Space::TIGHT)
            .grow(1.0);
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width()
    });
    let low_memory = installer.machine().and_then(|machine| {
        machine
            .environment
            .blockers()
            .into_iter()
            .find(|blocker| matches!(blocker, Blocker::LowMemory(_)))
    });
    scrollable(
        column! {
            fields::labeled(
                tr!("installer.system.graphics"),
                column_of(gpus).gap(Space::SNUG).fill_width(),
                None,
            )
            .fill_width();
            answers.nvidia_offer().map(|_| {
                fields::toggle(
                    tr!("installer.system.nvidia"),
                    Some(tr!("installer.system.nvidia-detail")),
                    answers.nvidia,
                    Installer::nvidia,
                )
            });
            fields::toggle(
                tr!("installer.system.unfree"),
                Some(tr!("installer.system.unfree-detail")),
                answers.allow_unfree,
                Installer::unfree,
            );
            collapsible(fields::problem(installer, Topic::Unfree).map(|problem| {
                fields::notice(MaterialSymbol::ERROR, palette().danger, problem)
            }))
            .fill_width();
            rule();
            fields::toggle(
                tr!("installer.system.ssh"),
                Some(tr!("installer.system.ssh-detail")),
                answers.openssh,
                Installer::openssh,
            );
            collapsible(answers.openssh.then(|| {
                fields::toggle(
                    tr!("installer.system.ssh-passwords"),
                    Some(tr!("installer.system.ssh-passwords-detail")),
                    answers.ssh_password_auth,
                    Installer::ssh_passwords,
                )
            }))
            .fill_width();
            fields::toggle(
                tr!("installer.system.sudo-rs"),
                Some(tr!("installer.system.sudo-rs-detail")),
                answers.sudo_rs,
                Installer::sudo_rs,
            );
            low_memory.map(|blocker| {
                fields::notice(MaterialSymbol::WARNING, palette().warning, wording::blocker(&blocker))
            });
        }
        .gap(Space::NORMAL)
        .fill_width(),
    )
    .fill()
}
