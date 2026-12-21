use rikka_app::prelude::*;
use rikka_ui::Element;
use rikka_widgets::column;
use wine_launch::{GpuVendor, Host, Ntsync, Priorities};
use wine_runners::CpuLevel;

use crate::widgets::status_line;
use crate::wine::Wine;

fn gpu_names(host: &Host) -> String {
    let names: Vec<String> = host
        .gpus
        .iter()
        .map(|vendor| match vendor {
            GpuVendor::Amd => "AMD".to_owned(),
            GpuVendor::Intel => "Intel".to_owned(),
            GpuVendor::Nvidia => "NVIDIA".to_owned(),
            GpuVendor::Other(code) => format!("{code:#06x}"),
        })
        .collect();
    names.join(", ")
}

fn level_name(level: CpuLevel) -> &'static str {
    match level {
        CpuLevel::V1 => "x86-64",
        CpuLevel::V2 => "x86-64-v2",
        CpuLevel::V3 => "x86-64-v3",
        CpuLevel::V4 => "x86-64-v4",
    }
}

pub(crate) fn view(wine: &Wine) -> Element {
    let Some(host) = &wine.host else {
        return container(spinner().extent(Length::px(24.0)))
            .center()
            .fill()
            .any();
    };
    let ntsync = status_line(
        tr!("wine.system.ntsync"),
        match host.ntsync {
            Ntsync::Available => None,
            Ntsync::NotLoaded => Some(tr!("wine.system.ntsync-unloaded")),
            Ntsync::KernelTooOld => Some(tr!(
                "wine.system.ntsync-kernel",
                kernel = host.kernel.as_str()
            )),
        },
    );
    let priorities = status_line(
        tr!("wine.system.priorities"),
        match host.priorities {
            Priorities::Full => None,
            Priorities::Limited => Some(tr!("wine.system.priorities-limited")),
        },
    );
    let environment = status_line(
        tr!("wine.system.host"),
        host.environment
            .is_none()
            .then(|| tr!("wine.system.host-missing")),
    );
    let wayland = status_line(
        tr!("wine.system.wayland"),
        (!host.wayland).then(|| tr!("wine.system.wayland-missing")),
    );
    let gpus = match host.gpus.is_empty() {
        true => tr!("wine.system.gpu-unknown"),
        false => Label::from(gpu_names(host)),
    };
    let level = CpuLevel::detect();
    let body = column! {
        text(tr!("wine.system.title")).title().bold();
        card(
            column! {
                ntsync;
                priorities;
                environment;
                wayland;
            }
            .gap(Space::ROOMY)
            .fill_width(),
        );
        heading(tr!("wine.system.hardware"));
        card(
            column! {
                field(tr!("wine.system.kernel"), text(host.kernel.clone()).label().muted());
                field(tr!("wine.system.gpus"), text(gpus).label().muted());
                field(tr!("wine.system.cpu"), text(level_name(level)).label().muted());
            }
            .gap(Space::NORMAL)
            .fill_width(),
        );
    }
    .gap(Space::NORMAL)
    .padding(Inset::all(Space::WIDE))
    .max_width(820.0)
    .fill_width();
    scrollable(body).fill().any()
}
