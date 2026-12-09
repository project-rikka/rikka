use animator_cast::Subject;
use animator_motion_export::Reason;
use rikka_app::prelude::*;
use rikka_widgets::{column_of, radio};

use super::{STAGE, labelled};
use crate::animator::{Animator, Exported, MotionExporting, Offer, Target};

const WIDTH: f32 = 440.0;

pub(super) fn sheet(animator: &Animator, exporting: &MotionExporting) -> Element {
    let offers = exporting.offers();
    let mut rows = vec![
        labelled(
            tr!("animator.motion_export.subject"),
            target_picker(animator, exporting),
        )
        .any(),
        labelled(
            tr!("animator.motion_export.format"),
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
                tr!("animator.motion_export.meshes"),
                switch(exporting.meshes())
                    .on_toggle(|animator: &mut Animator, on: bool| animator.set_motion_meshes(on)),
            ),
        ));
    }
    dialog(
        tr!("animator.motion_export.title"),
        column_of(rows).gap(Space::ROOMY).fill_width(),
    )
    .cancel(
        tr!("animator.motion_export.cancel"),
        |animator: &mut Animator| {
            animator.close_motion_export();
        },
    )
    .accept(
        tr!("animator.motion_export.export"),
        |animator: &mut Animator| {
            animator.export_motion();
        },
    )
    .ready(!exporting.is_asking())
    .width(WIDTH)
    .keyed("animator-motion-export")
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

fn target_picker(animator: &Animator, exporting: &MotionExporting) -> impl View {
    let labels: Vec<Label> = exporting
        .targets()
        .map(|target| animator.target_label(target))
        .collect();
    combo(Some(exporting.chosen()))
        .options(labels)
        .on_select(|animator: &mut Animator, chosen: usize| animator.choose_motion_target(chosen))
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
                    .on_select(move |animator: &mut Animator| {
                        animator.choose_motion_format(chosen)
                    });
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
        Reason::SkeletonOnly => tr!("animator.motion_export.reason.skeleton_only"),
        Reason::NeedsHumanoid => tr!("animator.motion_export.reason.needs_humanoid"),
        Reason::NeedsMmdModel => tr!("animator.motion_export.reason.needs_mmd_model"),
        Reason::NotInVmd => tr!("animator.motion_export.reason.not_in_vmd"),
        Reason::SoundOnlyRikka => tr!("animator.motion_export.reason.sound_only_rikka"),
    }
}
