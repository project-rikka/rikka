use std::sync::{Arc, LazyLock};

use rikka_types::Rect;
use rikka_ui::{Align, Element, IconSource, ImageSource, Length, Styled, View, motion, palette};
use rikka_widgets::{ControlSize, container, icon};
use shell_kit::highlight_button;

use crate::axis;
use crate::cluster::{CAPSULE_GAP, DEPTH, INSET, RADIUS};
use crate::indicators::Kind;
use crate::state::Bar;
use crate::status::{self, Status};
use crate::tray;
use crate::workspaces::Slots;

const LOGO: f32 = 18.0;

const LOGO_SLOT: f32 = ControlSize::Small.height();

const CHEVRON: &str = "strip.chevron";

static SNOWFLAKE: LazyLock<Arc<[u8]>> =
    LazyLock::new(|| Arc::from(*include_bytes!("../../assets/nix-snowflake.svg")));

#[must_use]
pub(crate) fn logo() -> impl View {
    let snowflake = ImageSource::vector(Arc::clone(&SNOWFLAKE));
    container(
        icon(IconSource::Mask(snowflake))
            .extent(Length::px(LOGO))
            .color(palette().accent),
    )
    .center()
    .size(Length::px(LOGO_SLOT), Length::px(LOGO_SLOT))
}

#[must_use]
pub(crate) fn workspaces(bar: &Bar) -> impl View {
    Slots::new(
        bar.showing(),
        bar.holding().to_vec(),
        bar.dock().axis(),
        |bar: &mut Bar, number| {
            bar.show(number);
        },
    )
}

#[must_use]
pub(crate) fn cluster(bar: &Bar) -> impl View {
    let axis = bar.dock().axis();
    let shared = bar.shared();
    axis::line(axis, tray(bar))
        .extend(indicators(bar))
        .push(status::status(Status {
            daemons: &shared.daemons,
            bell: bar.bell(),
            percentage: shared.percentage.is_shown(),
            volume_level: shared.shelf.shows(Kind::Volume),
            axis,
        }))
        .gap(CAPSULE_GAP)
        .align_items(Align::Center)
}

fn tray(bar: &Bar) -> Option<impl View> {
    let shared = bar.shared();
    let unfolded = shared.fold.is_unfolded();
    let edge = bar.dock().edge();
    shared
        .tray
        .read(|tray| tray::chevron(tray, unfolded, edge))
        .map(|chevron| motion::mark(CHEVRON, chevron))
}

fn indicators(bar: &Bar) -> Vec<Element> {
    let shelf = &bar.shared().shelf;
    let axis = bar.dock().axis();
    let capsule = palette().surface;
    shelf
        .marks(axis)
        .into_iter()
        .map(|(kind, mark)| {
            motion::mark(
                kind,
                highlight_button(
                    container(mark).padding(axis::padding(axis, INSET, DEPTH)),
                    move |bar: &mut Bar, at: Rect| bar.indicate(kind, at),
                )
                .pressed(shelf.is_open(kind))
                .filled(capsule)
                .radius(RADIUS),
            )
        })
        .collect()
}
