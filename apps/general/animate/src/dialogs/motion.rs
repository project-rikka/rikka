use animate_cast::Subject;
use animate_motion_export::Reason;
use rikka_app::prelude::*;
use rikka_widgets::{column_of, radio};

use super::{STAGE, labelled};
use crate::animate::{Animate, Exported, MotionExporting, Offer, Target};

const WIDTH: f32 = 440.0;

pub(super) fn sheet(animate: &Animate, exporting: &MotionExporting) -> Element {
    let offers = exporting.offers();
    let mut rows = vec![
        labelled(
            tr!("animate.motion_export.subject"),
            target_picker(animate, exporting),
        )
        .any(),
        labelled(
            tr!("animate.motion_export.format"),
            format_picker(&offers, exporting.format()),
        )
        .any(),
    ];
    let reasons = reasons(&offers);
    if !reasons.is_empty() {
        rows.push(motion::swap(
            ("reasons", exporting.chosen()),
            column_of(
                reasons
                    .into_iter()
                    .map(|reason| {
                        text(reason_label(reason))
                            .caption()
                            .muted()
                            .fill_width()
                            .any()
                    })
                    .collect::<Vec<_>>(),
            )
            .gap(Space::TIGHT)
            .fill_width(),
        ));
    }
    let meshes = matches!(exporting.format(), Exported::Model(format) if format.carries_meshes())
        && carries_meshes(exporting.target());
    if meshes {
        rows.push(motion::unfold(
            "meshes",
            labelled(
                tr!("animate.motion_export.meshes"),
                switch(exporting.meshes())
                    .on_toggle(|animate: &mut Animate, on: bool| animate.set_motion_meshes(on)),
            ),
        ));
    }
    dialog(
        tr!("animate.motion_export.title"),
        column_of(rows).gap(Space::ROOMY).fill_width(),
    )
    .cancel(
        tr!("animate.motion_export.cancel"),
        |animate: &mut Animate| {
            animate.close_motion_export();
        },
    )
    .accept(
        tr!("animate.motion_export.export"),
        |animate: &mut Animate| {
            animate.export_motion();
        },
    )
    .ready(!exporting.is_asking())
    .width(WIDTH)
    .keyed("animate-motion-export")
    .centered_on(STAGE)
    .build()
}

fn carries_meshes(target: Target) -> bool {
    matches!(
        target,
        Target::Scene
            | Target::Subject(Subject::Figure(_) | Subject::Stage | Subject::Accessory(_))
    )
}

fn target_picker(animate: &Animate, exporting: &MotionExporting) -> impl View {
    let labels: Vec<Label> = exporting
        .targets()
        .map(|target| animate.target_label(target))
        .collect();
    combo(Some(exporting.chosen()))
        .options(labels)
        .on_select(|animate: &mut Animate, chosen: usize| animate.choose_motion_target(chosen))
        .grow(1.0)
}

fn format_picker(offers: &[Offer], format: Exported) -> impl View {
    column_of(
        offers
            .iter()
            .map(|offer| {
                let chosen = offer.format;
                let choice = radio(chosen == format)
                    .label(text(chosen.name()))
                    .enabled(offer.held.is_ok())
                    .on_select(move |animate: &mut Animate| animate.choose_motion_format(chosen));
                match offer.held {
                    Ok(()) => choice.any(),
                    Err(reason) => choice.tooltip(reason_label(reason)).any(),
                }
            })
            .collect::<Vec<_>>(),
    )
    .gap(Space::TIGHT)
    .grow(1.0)
}

fn reasons(offers: &[Offer]) -> Vec<Reason> {
    let mut reasons: Vec<Reason> = Vec::new();
    for reason in offers.iter().filter_map(|offer| offer.held.err()) {
        if !reasons.contains(&reason) {
            reasons.push(reason);
        }
    }
    reasons
}

fn reason_label(reason: Reason) -> Label {
    match reason {
        Reason::SkeletonOnly => tr!("animate.motion_export.reason.skeleton_only"),
        Reason::NeedsHumanoid => tr!("animate.motion_export.reason.needs_humanoid"),
        Reason::NeedsMmdModel => tr!("animate.motion_export.reason.needs_mmd_model"),
        Reason::NotInVmd => tr!("animate.motion_export.reason.not_in_vmd"),
        Reason::SoundOnlyRikka => tr!("animate.motion_export.reason.sound_only_rikka"),
    }
}
