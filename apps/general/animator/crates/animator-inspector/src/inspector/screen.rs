use std::path::Path;

use animator_cast::{Prop, PropRole};
use animator_prop::PropKind;
use animator_screen::{Fit, Source, SourceKind};
use animator_ui::{heading, labelled, screen_fit_label, screen_source_label, toggle};
use rikka_app::prelude::*;

use crate::{Desk, ScreenChange, ScreenRow};

const SPEEDS: std::ops::RangeInclusive<f32> = 0.0..=4.0;
const BRIGHTNESS: std::ops::RangeInclusive<f32> = 0.0..=4.0;

pub(super) fn screens(desk: Desk<'_>, role: PropRole, prop: &Prop) -> Option<Element> {
    if prop.kind == PropKind::Camera {
        return None;
    }
    let rows = desk.screens_of(role);
    if rows.is_empty() {
        return None;
    }
    let many = rows.len() > 1;
    let parts = rows
        .into_iter()
        .enumerate()
        .flat_map(|(index, row)| screen(desk, role, index, row, many));
    Some(column_of(parts).gap(Space::TIGHT).fill_width().any())
}

fn screen(
    desk: Desk<'_>,
    role: PropRole,
    index: usize,
    row: ScreenRow,
    many: bool,
) -> Vec<Element> {
    let change = move |change: ScreenChange| {
        desk.act(move |studio| studio.change_screen(role, index, change.clone()))
    };
    let title = match many {
        true => tr!(
            "animator.screen_row.title_of",
            surface = row.surface.as_str()
        ),
        false => tr!("animator.screen_row.title"),
    };
    let kind = row.display.source.kind();
    let stop = button(text(tr!("animator.screen_row.stop")).caption().no_wrap())
        .small()
        .focusless()
        .ghost()
        .on_press(change(ScreenChange::Stop));
    let top = row_of([container(heading(title)).grow(1.0).any(), stop.any()])
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .fill_width()
        .any();
    let mut parts = vec![top, source_row(desk, role, index, kind)];
    match &row.display.source {
        Source::Off | Source::Mirror => {}
        Source::Camera(name) => parts.push(camera_row(desk, role, index, name)),
        Source::Video(footage) => {
            parts.push(file_row(desk, role, index, &footage.path));
            parts.push(
                row_of([
                    container(
                        button(text(tr!("animator.screen_row.start_here")).caption())
                            .small()
                            .focusless()
                            .on_press(change(ScreenChange::StartHere)),
                    )
                    .grow(1.0)
                    .any(),
                    container(toggle(
                        tr!("animator.screen_row.loop"),
                        footage.timing.looping,
                        desk.act_with(move |studio, on: bool| {
                            studio.change_screen(role, index, ScreenChange::Looping(on));
                        }),
                    ))
                    .grow(1.0)
                    .any(),
                ])
                .gap(Space::TIGHT)
                .align_items(Align::Center)
                .fill_width()
                .any(),
            );
            parts.push(number_row(
                desk,
                tr!("animator.screen_row.speed"),
                footage.timing.speed,
                SPEEDS,
                ScreenChange::Speed,
                (role, index),
            ));
        }
        Source::Image(path) => parts.push(file_row(desk, role, index, path)),
    }
    if !matches!(kind, SourceKind::Off | SourceKind::Mirror) {
        parts.push(fit_row(desk, role, index, row.display.fit));
    }
    if kind != SourceKind::Off {
        parts.push(number_row(
            desk,
            tr!("animator.screen_row.brightness"),
            row.brightness,
            BRIGHTNESS,
            ScreenChange::Brightness,
            (role, index),
        ));
    }
    parts
}

fn source_row(desk: Desk<'_>, role: PropRole, index: usize, kind: SourceKind) -> Element {
    labelled(
        tr!("animator.screen_row.source"),
        combo(Some(kind.option()))
            .options(SourceKind::ALL.map(screen_source_label))
            .on_select(desk.act_with(move |studio, chosen: usize| {
                if let Some(kind) = SourceKind::ALL.get(chosen) {
                    studio.change_screen(role, index, ScreenChange::Source(*kind));
                }
            }))
            .focusless()
            .control_size(ControlSize::Small)
            .fill_width(),
        None,
    )
}

fn camera_row(desk: Desk<'_>, role: PropRole, index: usize, name: &str) -> Element {
    let cameras = desk.camera_names();
    let chosen = cameras.iter().position(|held| held == name);
    let offered = cameras.clone();
    labelled(
        tr!("animator.screen_row.camera"),
        combo(chosen)
            .options(cameras.iter().map(|name| Label::from(name.as_str())))
            .on_select(desk.act_with(move |studio, at: usize| {
                if let Some(name) = offered.get(at) {
                    studio.change_screen(role, index, ScreenChange::Camera(name.clone()));
                }
            }))
            .focusless()
            .control_size(ControlSize::Small)
            .fill_width(),
        None,
    )
}

fn file_row(desk: Desk<'_>, role: PropRole, index: usize, path: &Path) -> Element {
    let name = path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    labelled(
        tr!("animator.screen_row.file"),
        button(text(Label::from(name)).caption().no_wrap())
            .small()
            .focusless()
            .on_press(desk.act(move |studio| {
                studio.change_screen(role, index, ScreenChange::ChooseFile);
            }))
            .fill_width(),
        None,
    )
}

fn fit_row(desk: Desk<'_>, role: PropRole, index: usize, fit: Fit) -> Element {
    labelled(
        tr!("animator.screen_row.fit"),
        segmented(fit.option())
            .segments(Fit::ALL.map(screen_fit_label))
            .control_size(ControlSize::Small)
            .on_select(desk.act_with(move |studio, chosen: usize| {
                if let Some(fit) = Fit::ALL.get(chosen) {
                    studio.change_screen(role, index, ScreenChange::Fit(*fit));
                }
            }))
            .fill_width(),
        None,
    )
}

fn number_row(
    desk: Desk<'_>,
    label: Label,
    value: f32,
    range: std::ops::RangeInclusive<f32>,
    change: fn(f32) -> ScreenChange,
    (role, index): (PropRole, usize),
) -> Element {
    labelled(
        label,
        number_field(value.clamp(*range.start(), *range.end()))
            .range(range)
            .step(0.05)
            .decimals(2)
            .control_size(ControlSize::Small)
            .on_commit(desk.act_with(move |studio, value: f32| {
                studio.change_screen(role, index, change(value));
            }))
            .fill_width(),
        None,
    )
}
