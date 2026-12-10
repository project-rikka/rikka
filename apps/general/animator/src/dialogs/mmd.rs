use animator_cast::{MmdAxis, Subject};
use animator_inspector::{Desk, Reach as StudioReach, outside_parents};
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use super::{STAGE, labelled};
use crate::animator::{Affine, Animator, MmdDialog, Reach, studio};

const WIDTH: f32 = 380.0;
const WIDE: f32 = 460.0;
const FIELD: f32 = 84.0;
const AXES: [MmdAxis; 3] = [MmdAxis::X, MmdAxis::Y, MmdAxis::Z];

pub(super) fn sheet(animator: &Animator, open: &MmdDialog) -> Element {
    let (title, body, width) = match open {
        MmdDialog::Numeric(numeric) => {
            let title = match numeric.reach {
                Reach::Bones => tr!("animator.mmd.dialog.numeric_bone"),
                Reach::Camera => tr!("animator.mmd.dialog.numeric_camera"),
            };
            (title, numeric_rows(numeric).any(), WIDE)
        }
        MmdDialog::Correction(correction) => {
            let title = match correction.reach {
                Reach::Bones => tr!("animator.mmd.dialog.correct_bone"),
                Reach::Camera => tr!("animator.mmd.dialog.correct_camera"),
            };
            (title, correction_rows(correction).any(), WIDE)
        }
        MmdDialog::MorphScale(pair) => (
            tr!("animator.mmd.dialog.morph_scale"),
            pair_row(tr!("animator.mmd.dialog.weight"), *pair, |dialog, pair| {
                if let MmdDialog::MorphScale(held) = dialog {
                    *held = pair;
                }
            })
            .any(),
            WIDE,
        ),
        MmdDialog::CenterBias(bias) => (
            tr!("animator.mmd.dialog.center_bias"),
            triple(
                tr!("animator.mmd.dialog.bias"),
                *bias,
                2,
                |dialog, axis, value| {
                    if let MmdDialog::CenterBias(bias) = dialog {
                        bias[axis] = value;
                    }
                },
            )
            .any(),
            WIDE,
        ),
        MmdDialog::Blink { from, to } => (
            tr!("animator.mmd.dialog.blink"),
            column! {
                labelled(
                    tr!("animator.mmd.dialog.from"),
                    frame_field(*from, |dialog, frame| {
                        if let MmdDialog::Blink { from, .. } = dialog {
                            *from = frame;
                        }
                    }),
                );
                labelled(
                    tr!("animator.mmd.dialog.to"),
                    frame_field(*to, |dialog, frame| {
                        if let MmdDialog::Blink { to, .. } = dialog {
                            *to = frame;
                        }
                    }),
                );
            }
            .gap(Space::ROOMY)
            .fill_width()
            .any(),
            WIDTH,
        ),
        MmdDialog::Scaling(scaling) => (
            tr!("animator.mmd.dialog.scaling"),
            scaling_rows(*scaling, animator.subject()).any(),
            WIDTH,
        ),
        MmdDialog::LipShift(by) => (
            tr!("animator.mmd.dialog.lip_shift"),
            labelled(
                tr!("animator.mmd.dialog.frames"),
                number_field(*by as f32)
                    .range(-100_000.0..=100_000.0)
                    .control_size(ControlSize::Small)
                    .on_commit(|animator: &mut Animator, frames: f32| {
                        if let Some(MmdDialog::LipShift(by)) = animator.mmd_dialog_mut() {
                            *by = frames.round() as i32;
                        }
                    })
                    .width(FIELD),
            )
            .any(),
            WIDTH,
        ),
        MmdDialog::OutsideParents => (tr!("animator.mmd.dialog.outside"), outside(animator), WIDE),
        MmdDialog::GroundShadow(brightness) => (
            tr!("animator.mmd.dialog.ground_shadow"),
            labelled(
                tr!("animator.mmd.dialog.brightness"),
                row! {
                    slider(*brightness)
                        .range(0.0..=2.0)
                        .control_size(ControlSize::Small)
                        .on_change(|animator: &mut Animator, value: f32| {
                            if let Some(MmdDialog::GroundShadow(held)) = animator.mmd_dialog_mut() {
                                *held = value;
                            }
                        })
                        .grow(1.0);
                    text(format!("{brightness:.2}")).caption().tabular().no_wrap();
                }
                .gap(Space::TIGHT)
                .align_items(Align::Center)
                .grow(1.0),
            )
            .any(),
            WIDTH,
        ),
    };
    let built = dialog(title, body).cancel(
        tr!("animator.mmd.dialog.cancel"),
        |animator: &mut Animator| {
            animator.close_mmd_dialog();
        },
    );
    let built = match open {
        MmdDialog::OutsideParents => built,
        _ => built.accept(tr!("animator.mmd.dialog.ok"), |animator: &mut Animator| {
            animator.accept_mmd_dialog();
        }),
    };
    built
        .width(width)
        .keyed(("animator-mmd-dialog", std::mem::discriminant(open)))
        .centered_on(STAGE)
        .build()
}

fn frame_field(frame: u32, set: fn(&mut MmdDialog, u32)) -> impl View {
    number_field(frame as f32)
        .range(0.0..=1_000_000.0)
        .control_size(ControlSize::Small)
        .on_commit(move |animator: &mut Animator, value: f32| {
            if let Some(dialog) = animator.mmd_dialog_mut() {
                set(dialog, value.max(0.0).round() as u32);
            }
        })
        .width(FIELD)
}

fn value_field(
    value: f32,
    decimals: u8,
    set: impl Fn(&mut MmdDialog, f32) + Copy + 'static,
) -> impl View {
    number_field(value)
        .decimals(decimals)
        .step(match decimals {
            0 => 1.0,
            _ => 0.1,
        })
        .control_size(ControlSize::Small)
        .on_commit(move |animator: &mut Animator, value: f32| {
            if let Some(dialog) = animator.mmd_dialog_mut() {
                set(dialog, value);
            }
        })
        .width(FIELD)
}

fn triple(
    caption: Label,
    values: [f32; 3],
    decimals: u8,
    set: fn(&mut MmdDialog, usize, f32),
) -> impl View {
    let cells: Vec<Element> = (0..3)
        .map(|axis| {
            row! {
                text(AXES[axis].letter()).caption().muted().no_wrap();
                value_field(values[axis], decimals, move |dialog, value| set(dialog, axis, value));
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center)
            .any()
        })
        .collect();
    labelled(caption, row_of(cells).gap(Space::SNUG))
}

fn numeric_rows(numeric: &crate::animator::Numeric) -> impl View {
    let distance = (numeric.reach == Reach::Camera).then(|| {
        labelled(
            tr!("animator.mmd.dialog.distance"),
            value_field(numeric.distance, 2, |dialog, value| {
                if let MmdDialog::Numeric(numeric) = dialog {
                    numeric.distance = value;
                }
            }),
        )
    });
    let caption = match numeric.reach {
        Reach::Bones => tr!("animator.mmd.dialog.position"),
        Reach::Camera => tr!("animator.mmd.dialog.center"),
    };
    column! {
        triple(caption, numeric.position, 2, |dialog, axis, value| {
            if let MmdDialog::Numeric(numeric) = dialog {
                numeric.position[axis] = value;
            }
        });
        triple(tr!("animator.mmd.dialog.angles"), numeric.angles, 1, |dialog, axis, value| {
            if let MmdDialog::Numeric(numeric) = dialog {
                numeric.angles[axis] = value;
            }
        });
        if let Some(distance) = distance {
            distance;
        }
    }
    .gap(Space::ROOMY)
    .fill_width()
}

fn pair_row(
    caption: Label,
    pair: Affine,
    set: impl Fn(&mut MmdDialog, Affine) + Copy + 'static,
) -> impl View {
    labelled(
        caption,
        row! {
            text("×").caption().muted();
            value_field(pair.times, 3, move |dialog, times| set(dialog, Affine { times, ..pair }));
            text("+").caption().muted();
            value_field(pair.plus, 3, move |dialog, plus| set(dialog, Affine { plus, ..pair }));
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center),
    )
}

fn correction_rows(correction: &crate::animator::Correction) -> impl View {
    let position: Vec<Element> = (0..3)
        .map(|axis| {
            pair_row(
                Label::from(format!(
                    "{} {}",
                    tr!("animator.mmd.dialog.position"),
                    AXES[axis].letter()
                )),
                correction.position[axis],
                move |dialog, pair| set_pair(dialog, axis, false, pair),
            )
            .any()
        })
        .collect();
    let angles: Vec<Element> = (0..3)
        .map(|axis| {
            pair_row(
                Label::from(format!(
                    "{} {}",
                    tr!("animator.mmd.dialog.angles"),
                    AXES[axis].letter()
                )),
                correction.angles[axis],
                move |dialog, pair| set_pair(dialog, axis, true, pair),
            )
            .any()
        })
        .collect();
    let mut rows = position;
    rows.extend(angles);
    if correction.reach == Reach::Camera {
        rows.push(
            pair_row(
                tr!("animator.mmd.dialog.distance"),
                correction.distance,
                |dialog, pair| {
                    if let MmdDialog::Correction(correction) = dialog {
                        correction.distance = pair;
                    }
                },
            )
            .any(),
        );
        rows.push(
            pair_row(
                tr!("animator.mmd.dialog.fov"),
                correction.fov,
                |dialog, pair| {
                    if let MmdDialog::Correction(correction) = dialog {
                        correction.fov = pair;
                    }
                },
            )
            .any(),
        );
    }
    column_of(rows).gap(Space::NORMAL).fill_width()
}

fn set_pair(dialog: &mut MmdDialog, axis: usize, angles: bool, pair: Affine) {
    if let MmdDialog::Correction(correction) = dialog {
        match angles {
            true => correction.angles[axis] = pair,
            false => correction.position[axis] = pair,
        }
    }
}

fn scaling_rows(scaling: crate::animator::Scaling, subject: Option<Subject>) -> impl View {
    let figure = matches!(subject, Some(Subject::Figure(_)));
    let toggle = |label: Label, on: bool, set: fn(&mut crate::animator::Scaling, bool)| {
        checkbox(on)
            .label(text(label).caption().no_wrap())
            .control_size(ControlSize::Small)
            .on_toggle(move |animator: &mut Animator, on: bool| {
                if let Some(MmdDialog::Scaling(scaling)) = animator.mmd_dialog_mut() {
                    set(scaling, on);
                }
            })
    };
    column! {
        labelled(
            tr!("animator.mmd.dialog.frames"),
            row! {
                frame_field(scaling.from, |dialog, frame| {
                    if let MmdDialog::Scaling(scaling) = dialog {
                        scaling.from = frame;
                    }
                });
                text("～").caption().muted();
                frame_field(scaling.to, |dialog, frame| {
                    if let MmdDialog::Scaling(scaling) = dialog {
                        scaling.to = frame;
                    }
                });
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center),
        );
        labelled(
            tr!("animator.mmd.dialog.ratio"),
            value_field(scaling.ratio, 3, |dialog, ratio| {
                if let MmdDialog::Scaling(scaling) = dialog {
                    scaling.ratio = ratio.max(0.001);
                }
            }),
        );
        if figure {
            row! {
                toggle(tr!("animator.mmd.dialog.bones"), scaling.bones, |scaling, on| scaling.bones = on);
                toggle(tr!("animator.mmd.dialog.morphs"), scaling.morphs, |scaling, on| scaling.morphs = on);
                toggle(tr!("animator.mmd.dialog.switches"), scaling.switches, |scaling, on| scaling.switches = on);
            }
            .gap(Space::SNUG);
        }
    }
    .gap(Space::ROOMY)
    .fill_width()
}

fn outside(animator: &Animator) -> Element {
    let desk = Desk::new(animator, StudioReach::new(studio));
    match animator.subject() {
        Some(Subject::Figure(id)) => outside_parents(desk, id)
            .unwrap_or_else(|| text(tr!("animator.mmd.dialog.no_outside")).caption().any()),
        _ => text(tr!("animator.mmd.dialog.no_outside")).caption().any(),
    }
}
