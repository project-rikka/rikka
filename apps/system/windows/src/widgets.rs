use std::hash::Hash;
use std::path::Path;
use std::sync::Arc;

use rikka_app::prelude::*;
use rikka_ui::IntoHandler;
use rikka_widgets::row;
use windows_launch::{Feature, Reason, Support};
use windows_library::Kind;

pub(crate) fn labelled(symbol: MaterialSymbol, label: impl Into<Label>) -> impl View {
    row! {
        icon(symbol).extent(Length::px(18.0));
        text(label).no_wrap();
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
}

pub(crate) fn icon_button<Marker>(
    symbol: MaterialSymbol,
    tooltip: impl Into<Label>,
    press: impl IntoHandler<(), (), Marker>,
) -> Element {
    button(icon(symbol).extent(Length::px(18.0)))
        .ghost()
        .icon_only()
        .on_press(press)
        .tooltip(tooltip.into())
}

pub(crate) fn stat(symbol: MaterialSymbol, value: impl Into<Label>) -> Element {
    row! {
        icon(symbol).extent(Length::px(15.0)).color(palette().text_muted);
        text(value).caption().muted().no_wrap();
    }
    .gap(Space::TIGHT)
    .align_items(Align::Center)
    .any()
}

pub(crate) fn rolling_stat(symbol: MaterialSymbol, value: (Label, f64)) -> Element {
    row! {
        icon(symbol).extent(Length::px(15.0)).color(palette().text_muted);
        text(value.0).caption().muted().no_wrap().odometer(Counting::Value(value.1));
    }
    .gap(Space::TIGHT)
    .align_items(Align::Center)
    .any()
}

pub(crate) fn failure(key: impl Hash, message: Option<&str>) -> Collapsible {
    let shown = message.map(|message| {
        motion::swap(
            (hash_key(&key), message.to_owned()),
            row! {
                icon(MaterialSymbol::ERROR).extent(Length::px(16.0)).color(palette().danger);
                text(message.to_owned()).caption().color(palette().danger).grow(1.0).min_width(0.0);
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width(),
        )
    });
    collapsible(shown).lead(Space::SNUG).fill_width()
}

pub(crate) fn note(symbol: MaterialSymbol, tint: Color, message: impl Into<Label>) -> Element {
    row! {
        icon(symbol).extent(Length::px(16.0)).color(tint);
        text(message).caption().grow(1.0).min_width(0.0);
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width()
    .any()
}

fn hash_key(key: &impl Hash) -> u64 {
    rikka_ui::hash_of(key)
}

pub(crate) fn picture(icon_path: Option<&Path>, kind: Kind, side: f32, radius: f32) -> Element {
    match icon_path {
        Some(path) => container(
            image(ImageSource::file(Arc::from(path)))
                .fit(ImageFit::Contain)
                .fill(),
        )
        .padding(Inset::all(side * 0.08))
        .background(palette().surface_variant)
        .radius(radius)
        .size(Length::px(side), Length::px(side))
        .any(),
        None => placeholder(kind_symbol(kind), side, radius),
    }
}

pub(crate) fn placeholder(symbol: MaterialSymbol, side: f32, radius: f32) -> Element {
    container(
        icon(symbol)
            .extent(Length::px((side * 0.46).max(14.0)))
            .color(palette().text_muted),
    )
    .center()
    .background(palette().surface_variant)
    .radius(radius)
    .size(Length::px(side), Length::px(side))
    .any()
}

pub(crate) fn disk_size(path: &Path) -> Element {
    let measured = path.to_path_buf();
    let size = fetch_blocking(("windows-disk-size", measured.clone()), move || {
        windows_files::disk_usage(&measured)
    });
    match size {
        Fetch::Loading => motion::swap(
            "measuring",
            text(tr!("windows.size.measuring"))
                .caption()
                .muted()
                .no_wrap(),
        ),
        Fetch::Ready(bytes) => motion::swap(
            ("measured", *bytes),
            text(crate::format::bytes(*bytes))
                .caption()
                .muted()
                .no_wrap(),
        ),
        Fetch::Failed(error) => motion::swap(
            "unmeasured",
            text(tr!("windows.size.unknown"))
                .caption()
                .muted()
                .no_wrap()
                .tooltip(Label::from(error.to_string())),
        ),
    }
}

pub(crate) fn kind_symbol(kind: Kind) -> MaterialSymbol {
    match kind {
        Kind::Game => MaterialSymbol::SPORTS_ESPORTS,
        Kind::Application => MaterialSymbol::WINDOW,
    }
}

pub(crate) fn unsupported(support: &Support) -> Option<Label> {
    match support {
        Support::Available => None,
        Support::Unavailable(reason) => Some(reason_text(reason)),
    }
}

pub(crate) fn feature_label(feature: Feature) -> Label {
    match feature {
        Feature::WaylandDriver => tr!("windows.settings.wayland"),
        Feature::Hdr => tr!("windows.settings.hdr"),
        Feature::Gamescope => tr!("windows.settings.gamescope"),
        Feature::Nvapi => tr!("windows.settings.nvapi"),
        Feature::DlssUpgrade => tr!("windows.settings.dlss"),
        Feature::Fsr4Upgrade => tr!("windows.settings.fsr4"),
        Feature::XessUpgrade => tr!("windows.settings.xess"),
        Feature::ShaderAsync => tr!("windows.settings.shader-async"),
        Feature::Protonfixes => tr!("windows.settings.protonfixes"),
    }
}

pub(crate) fn reason_text(reason: &Reason) -> Label {
    match reason {
        Reason::UnknownRunner => tr!("windows.capability.unknown-runner"),
        Reason::OutdatedRunner { minimum } => tr!(
            "windows.capability.outdated-runner",
            version = minimum.to_string().as_str()
        ),
        Reason::NotInFamily(family) => {
            tr!("windows.capability.not-in-family", family = family.name())
        }
        Reason::MissingFromRunner(file) => tr!("windows.capability.missing-file", file = *file),
        Reason::MissingTool(tool) => tr!("windows.capability.missing-tool", tool = *tool),
        Reason::NoHdrOutput => tr!("windows.capability.no-hdr-output"),
    }
}
