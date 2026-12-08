use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::installer::{Installer, Power};
use crate::progress::{Outcome, StageState};
use crate::wording;

const LOG_HEIGHT: f32 = 180.0;
const STATE_ICON: f32 = 20.0;
const OUTCOME_ICON: f32 = 40.0;

pub(super) fn page(installer: &Installer) -> impl View {
    let progress = installer.progress();
    let headline = match progress.outcome() {
        None => motion::swap("running", running(installer)),
        Some(Outcome::Finished) => motion::mark("finished", finished()),
        Some(Outcome::Failed(reason)) => motion::swap("failed", failed(reason)),
    };
    column! {
        headline;
        stages(installer).grow(1.0).fill_width();
        log(installer);
    }
    .gap(Space::ROOMY)
    .fill()
}

fn running(installer: &Installer) -> impl View {
    let state = installer.progress();
    let current = state
        .current()
        .map_or_else(|| tr!("installer.install.preparing"), wording::stage);
    column! {
        progress(state.fraction()).fill_width();
        motion::roll(current.to_string(), text(current).label());
        text(tr!("installer.install.keep-on")).caption().muted();
    }
    .gap(Space::SNUG)
    .fill_width()
}

fn finished() -> impl View {
    icon(MaterialSymbol::CHECK_CIRCLE)
        .extent(Length::px(OUTCOME_ICON))
        .color(palette().success)
        .filled()
}

fn failed(reason: &str) -> impl View {
    let first = reason.lines().next().unwrap_or(reason).to_owned();
    row! {
        icon(MaterialSymbol::ERROR)
            .extent(Length::px(OUTCOME_ICON))
            .color(palette().danger)
            .filled();
        text(first).color(palette().danger).grow(1.0);
    }
    .gap(Space::NORMAL)
    .align_items(Align::Center)
    .fill_width()
}

fn stages(installer: &Installer) -> rikka_widgets::Flex {
    let progress = installer.progress();
    column_of(progress.stages().iter().map(|stage| {
        let state = progress.state_of(*stage);
        let marker = match state {
            StageState::Done => icon(MaterialSymbol::CHECK_CIRCLE)
                .extent(Length::px(STATE_ICON))
                .color(palette().success)
                .any(),
            StageState::Running => spinner().extent(Length::px(STATE_ICON)).any(),
            StageState::Pending => icon(MaterialSymbol::RADIO_BUTTON_UNCHECKED)
                .extent(Length::px(STATE_ICON))
                .color(palette().outline)
                .any(),
            StageState::Failed => icon(MaterialSymbol::CANCEL)
                .extent(Length::px(STATE_ICON))
                .color(palette().danger)
                .any(),
        };
        let ink = match state {
            StageState::Done | StageState::Running => palette().text,
            StageState::Pending => palette().text_muted,
            StageState::Failed => palette().danger,
        };
        row! {
            motion::mark((*stage as u8, state as u8), marker);
            text(wording::stage(*stage)).color(ink);
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .build()
        .keyed(("installer-stage", *stage as u8))
    }))
    .gap(Space::SNUG)
}

fn log(installer: &Installer) -> impl View {
    let shown = installer.is_log_shown().then(|| {
        let lines: Vec<String> = installer.progress().log().iter().cloned().collect();
        let count = lines.len();
        container(
            lazy_column(count, move |slot| {
                text(lines.get(slot.index).cloned().unwrap_or_default())
                    .caption()
                    .family(Family::Monospace)
                    .fill_width()
            })
            .follow(true)
            .fill(),
        )
        .surface()
        .radius(Corner::Control)
        .padding(Space::SNUG)
        .height(Length::px(LOG_HEIGHT))
        .fill_width()
    });
    collapsible(shown).fill_width()
}

pub(super) fn footer(installer: &Installer) -> impl View {
    let progress = installer.progress();
    let log_label = match installer.is_log_shown() {
        true => tr!("installer.install.hide-log"),
        false => tr!("installer.install.show-log"),
    };
    let live = installer.mode().is_live();
    row! {
        button(log_label).ghost().on_press(Installer::toggle_log);
        spacer();
        match progress.outcome() {
            None => None::<Element>,
            Some(Outcome::Finished) => Some(
                row! {
                    button(match live {
                        true => tr!("installer.power.off"),
                        false => tr!("installer.power.quit"),
                    })
                    .secondary()
                    .on_press(|installer: &mut Installer| installer.power(Power::PowerOff));
                    live.then(|| {
                        button(tr!("installer.power.reboot"))
                            .primary()
                            .on_press(|installer: &mut Installer| installer.power(Power::Reboot))
                    });
                }
                .gap(Space::SNUG)
                .any(),
            ),
            Some(Outcome::Failed(_)) => Some(
                row! {
                    button(tr!("installer.install.retry"))
                        .secondary()
                        .on_press(Installer::retry);
                }
                .any(),
            ),
        };
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width()
}
