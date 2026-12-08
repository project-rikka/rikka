mod account;
mod apps;
mod chrome;
mod fields;
mod install;
mod manual;
mod network;
mod region;
mod restore;
mod states;
mod steps;
mod storage;
mod summary;
mod system;
mod welcome;

use installer_core::Step;
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::art;
use crate::installer::{Installer, Phase};
use crate::progress::{Outcome, TRANSCRIPT};
use crate::wording;

const CARD_WIDTH: f32 = 760.0;
const CARD_HEIGHT: f32 = 720.0;
const ART_MIN_WIDTH: f32 = 1320.0;
const ART_HEIGHT: f32 = 860.0;
const ART_SHOWN: f32 = 0.8;
pub(crate) const STAGE: &str = "installer-stage";
const PAGE: &str = "installer-page";
const HEADING: &str = "installer-heading";

pub(crate) fn root(installer: &Installer) -> impl View {
    let shows_art = installer.width() >= ART_MIN_WIDTH;
    let stage = row! {
        if shows_art {
            motion::advance("installer-art", standing());
        }
        card(installer);
    }
    .gap(Space::WIDE)
    .align_items(Align::Center)
    .justify(Justify::Center)
    .grow(1.0)
    .fill_width();

    let mut layers = vec![
        column! {
            chrome::bar(installer);
            stage;
        }
        .padding(Space::ROOMY)
        .fill()
        .build()
        .keyed(STAGE),
    ];
    if installer.is_confirming() {
        layers.extend(summary::confirmation(installer));
    }
    if let Some(dialog) = installer.dialog() {
        layers.extend(manual::dialog(installer.manual_layout(), dialog));
    }
    column_of(layers).fill()
}

fn standing() -> impl View {
    let height = ART_HEIGHT / ART_SHOWN;
    let width = height * art::STANDING_ASPECT;
    container(
        image(art::standing())
            .fit(ImageFit::Contain)
            .natural_size(width, height)
            .width(Length::px(width))
            .height(Length::px(height)),
    )
    .align_x(Align::Center)
    .align_y(Align::Start)
    .clip_content()
    .width(Length::px(width))
    .height(Length::px(ART_HEIGHT))
    .shrink(1.0)
}

fn card(installer: &Installer) -> impl View {
    let content = match installer.phase() {
        Phase::Probing => motion::swap("probing", states::probing()),
        Phase::Unavailable(reason) => motion::swap("unavailable", states::unavailable(reason)),
        Phase::Blocked(blockers) => motion::swap("blocked", states::blocked(installer, blockers)),
        Phase::Ready => motion::swap("ready", flow(installer)),
    };
    container(content)
        .surface()
        .glass()
        .radius(Corner::Window)
        .padding(Space::LOOSE)
        .width(Length::px(CARD_WIDTH))
        .height(Length::px(CARD_HEIGHT))
        .shrink(1.0)
}

fn flow(installer: &Installer) -> impl View {
    let step = installer.step();
    column! {
        steps::indicator(installer);
        heading(installer);
        page_stack(step.index(), page(installer, step))
            .grow(1.0)
            .fill_width()
            .build()
            .keyed(PAGE);
        footer(installer);
    }
    .gap(Space::ROOMY)
    .fill()
}

fn heading(installer: &Installer) -> impl View {
    let step = installer.step();
    let (title, summary, phase) = match (step, installer.progress().outcome()) {
        (Step::Install, Some(Outcome::Finished)) => (
            tr!("installer.install.finished"),
            match installer.mode().is_live() {
                true => tr!("installer.install.finished-detail"),
                false => tr!("installer.install.finished-pretend"),
            },
            1,
        ),
        (Step::Install, Some(Outcome::Failed(_))) => (
            tr!("installer.install.failed"),
            tr!("installer.install.transcript", path = TRANSCRIPT),
            2,
        ),
        _ => (wording::step_title(step), wording::step_summary(step), 0),
    };
    motion::roll(
        (HEADING, step.index(), phase),
        column! {
            text(title).title();
            text(summary).muted();
        }
        .gap(Space::TIGHT)
        .fill_width(),
    )
}

fn page(installer: &Installer, step: Step) -> Element {
    match step {
        Step::Welcome => welcome::page(installer).any(),
        Step::Restore => restore::page(installer).any(),
        Step::Network => network::page(installer).any(),
        Step::Region => region::page(installer).any(),
        Step::Storage => storage::page(installer).any(),
        Step::Account => account::page(installer).any(),
        Step::Apps => apps::page(installer).any(),
        Step::System => system::page(installer).any(),
        Step::Summary => summary::page(installer).any(),
        Step::Install => install::page(installer).any(),
    }
}

fn footer(installer: &Installer) -> impl View {
    let step = installer.step();
    if step == Step::Install {
        return install::footer(installer).any();
    }
    let next = match step {
        Step::Summary => tr!("installer.action.install"),
        Step::Restore if installer.answers().restored.is_none() => tr!("installer.action.read"),
        _ => tr!("installer.action.next"),
    };
    let reading = installer.restoring().reading;
    row! {
        if step != Step::Welcome {
            button(tr!("installer.action.back"))
                .ghost()
                .enabled(!reading)
                .on_press(Installer::back);
        }
        spacer();
        fields::problem_count(installer);
        button(next)
            .primary()
            .loading(reading)
            .on_press(Installer::next);
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width()
    .any()
}
