use glam::Vec3;
use modeler_session::{Ground, Lay, Merge, Operation, Readout, Transform};
use rikka_app::prelude::*;
use rikka_widgets::{column, row, spinner};

use crate::editing::operation_name;
use crate::modeler::Modeler;

const CENTIMETRE: f32 = 0.01;
const WIDTH: f32 = 232.0;
const FIELD: f32 = 96.0;
const AXES: [&str; 3] = ["X", "Y", "Z"];
const LAID: [&str; 2] = ["U", "V"];

fn field(
    label: impl Into<Label>,
    value: f32,
    unit: Option<&'static str>,
    decimals: u8,
    change: impl Fn(f32) -> Operation + 'static,
) -> Element {
    let field = number_field(value)
        .decimals(decimals)
        .step(10f32.powi(-i32::from(decimals.min(1))))
        .control_size(ControlSize::Small)
        .on_commit(move |modeler: &mut Modeler, value: f32| modeler.adjust(change(value)))
        .width(FIELD);
    let field = match unit {
        Some(unit) => field.unit(unit),
        None => field,
    };
    line(label, field)
}

fn line(label: impl Into<Label>, control: impl View) -> Element {
    row! {
        text(label.into()).caption().muted().no_wrap();
        spacer().grow(1.0);
        control;
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width()
    .any()
}

fn length(
    label: impl Into<Label>,
    metres: f32,
    change: impl Fn(f32) -> Operation + 'static,
) -> Element {
    field(label, metres / CENTIMETRE, Some("cm"), 2, move |value| {
        change(value * CENTIMETRE)
    })
}

fn along(at: Vec3, change: impl Fn(Vec3) -> Operation + Clone + 'static) -> Vec<Element> {
    (0..3)
        .map(|axis| {
            let change = change.clone();
            length(AXES[axis], at[axis], move |value| {
                let mut at = at;
                at[axis] = value;
                change(at)
            })
        })
        .collect()
}

fn fields(operation: Operation) -> Vec<Element> {
    match operation {
        Operation::Transform(transform) => transformed(transform, Ground::Model),
        Operation::Lay(lay) => laid(lay),
        Operation::Extrude {
            height,
            shift,
            individual,
        } => along(shift, move |shift| Operation::Extrude {
            height,
            shift,
            individual,
        }),
        Operation::Inset {
            width,
            depth,
            individual,
        } => vec![
            length(tr!("modeler.value.width"), width, move |width| {
                Operation::Inset {
                    width,
                    depth,
                    individual,
                }
            }),
            length(tr!("modeler.value.depth"), depth, move |depth| {
                Operation::Inset {
                    width,
                    depth,
                    individual,
                }
            }),
        ],
        Operation::Bevel {
            width,
            segments,
            profile,
            points,
        } => vec![
            length(tr!("modeler.value.width"), width, move |width| {
                Operation::Bevel {
                    width: width.max(0.0),
                    segments,
                    profile,
                    points,
                }
            }),
            field(
                tr!("modeler.value.segments"),
                segments as f32,
                None,
                0,
                move |segments| Operation::Bevel {
                    width,
                    segments: segments.clamp(1.0, 64.0) as u32,
                    profile,
                    points,
                },
            ),
            field(
                tr!("modeler.value.profile"),
                profile,
                None,
                2,
                move |profile| Operation::Bevel {
                    width,
                    segments,
                    profile: profile.clamp(0.0, 1.0),
                    points,
                },
            ),
        ],
        Operation::LoopCut { edge, cuts, slide } => vec![
            field(
                tr!("modeler.value.cuts"),
                cuts as f32,
                None,
                0,
                move |cuts| Operation::LoopCut {
                    edge,
                    cuts: cuts.clamp(1.0, 64.0) as u32,
                    slide,
                },
            ),
            field(tr!("modeler.value.slide"), slide, None, 2, move |slide| {
                Operation::LoopCut {
                    edge,
                    cuts,
                    slide: slide.clamp(-1.0, 1.0),
                }
            }),
        ],
        Operation::Smooth {
            times,
            strength,
            along_surface,
        } => vec![
            field(
                tr!("modeler.value.times"),
                times as f32,
                None,
                0,
                move |times| Operation::Smooth {
                    times: times.clamp(1.0, 200.0) as u32,
                    strength,
                    along_surface,
                },
            ),
            field(
                tr!("modeler.value.strength"),
                strength,
                None,
                2,
                move |strength| Operation::Smooth {
                    times,
                    strength: strength.clamp(0.0, 1.0),
                    along_surface,
                },
            ),
        ],
        Operation::Merge(Merge::Distance(distance)) => {
            vec![length(
                tr!("modeler.value.distance"),
                distance,
                |distance| Operation::Merge(Merge::Distance(distance.max(0.0))),
            )]
        }
        Operation::Bridge { segments } => vec![field(
            tr!("modeler.value.segments"),
            segments as f32,
            None,
            0,
            |segments| Operation::Bridge {
                segments: segments.clamp(1.0, 64.0) as u32,
            },
        )],
        _ => Vec::new(),
    }
}

fn margin(margin: f32, change: impl Fn(f32) -> Lay + 'static) -> Element {
    field(
        tr!("modeler.value.margin"),
        margin * 100.0,
        Some("%"),
        2,
        move |margin| Operation::Lay(change(margin.clamp(0.0, 10.0) / 100.0)),
    )
}

fn choice(label: Label, is_on: bool, change: impl Fn(bool) -> Operation + 'static) -> Element {
    line(
        label,
        switch(is_on)
            .on_toggle(move |modeler: &mut Modeler, is_on: bool| modeler.adjust(change(is_on))),
    )
}

fn laid(lay: Lay) -> Vec<Element> {
    match lay {
        Lay::Transform(transform) => transformed(transform, Ground::Layout),
        Lay::Unwrap {
            finds_seams,
            margin: gap,
        } => vec![
            choice(
                tr!("modeler.value.finds_seams"),
                finds_seams,
                move |finds_seams| {
                    Operation::Lay(Lay::Unwrap {
                        finds_seams,
                        margin: gap,
                    })
                },
            ),
            margin(gap, move |margin| Lay::Unwrap {
                finds_seams,
                margin,
            }),
        ],
        Lay::Pack { margin: gap, turns } => vec![
            choice(tr!("modeler.value.turns"), turns, move |turns| {
                Operation::Lay(Lay::Pack { margin: gap, turns })
            }),
            margin(gap, move |margin| Lay::Pack { margin, turns }),
        ],
        Lay::Relax { rounds } => vec![field(
            tr!("modeler.value.times"),
            rounds as f32,
            None,
            0,
            |rounds| {
                Operation::Lay(Lay::Relax {
                    rounds: rounds.clamp(1.0, 500.0) as u32,
                })
            },
        )],
        _ => Vec::new(),
    }
}

fn transformed(transform: Transform, ground: Ground) -> Vec<Element> {
    let (axes, made): (_, fn(Transform) -> Operation) = match ground {
        Ground::Model => (0..3, Operation::Transform),
        Ground::Layout => (0..2, |transform| Operation::Lay(Lay::Transform(transform))),
    };
    if transform.scale != Vec3::ONE {
        return axes
            .map(|axis| {
                field(AXES[axis], transform.scale[axis], None, 3, move |value| {
                    let mut scale = transform.scale;
                    scale[axis] = value;
                    made(Transform { scale, ..transform })
                })
            })
            .collect();
    }
    let (axis, angle) = transform.turn.to_axis_angle();
    if angle.abs() > 1e-6 {
        return vec![field(
            tr!("modeler.value.angle"),
            angle.to_degrees(),
            Some("°"),
            1,
            move |degrees| {
                made(Transform {
                    turn: glam::Quat::from_axis_angle(axis, degrees.to_radians()),
                    ..transform
                })
            },
        )];
    }
    if ground == Ground::Layout {
        let shift = transform.shift;
        return axes
            .map(|axis| {
                field(LAID[axis], shift[axis], None, 4, move |value| {
                    let mut shift = shift;
                    shift[axis] = value;
                    made(Transform { shift, ..transform })
                })
            })
            .collect();
    }
    along(transform.shift, move |shift| {
        made(Transform { shift, ..transform })
    })
}

/// The values of the last operation, or nothing when it has none left to change.
pub(crate) fn card(modeler: &Modeler, ground: Ground) -> Option<Element> {
    let editing = modeler.editing.as_ref()?;
    editing.last.as_ref()?;
    let operation = *editing.session.last()?;
    if matches!(operation, Operation::Lay(_)) != (ground == Ground::Layout) {
        return None;
    }
    let fields = fields(operation);
    if editing.moving.is_some() || editing.running.is_some() || fields.is_empty() {
        return None;
    }
    let mut lines = vec![text(operation_name(&operation)).label().no_wrap().any()];
    lines.extend(fields);
    Some(
        container(column_of(lines).gap(Space::TIGHT).fill_width())
            .padding(Space::SNUG)
            .glass()
            .radius(Corner::Panel)
            .width(WIDTH)
            .any(),
    )
}

/// The operation that runs beside the window.
pub(crate) fn running(modeler: &Modeler) -> Option<Element> {
    let running = modeler.editing.as_ref()?.running.as_ref()?;
    let told = row! {
        spinner();
        text(running.name.clone()).label().no_wrap();
    };
    Some(
        container(told.gap(Space::SNUG).align_items(Align::Center))
            .padding(Space::SNUG)
            .glass()
            .radius(Corner::Panel)
            .any(),
    )
}

/// What the movement under way stands at.
pub(crate) fn readout(modeler: &Modeler, ground: Ground) -> Option<Element> {
    let moving = modeler.editing.as_ref()?.moving.as_ref()?;
    let modal = &moving.modal;
    if modal.ground() != ground {
        return None;
    }
    let value = match (modal.typed(), modal.readout()) {
        ("", Readout::Shift(at)) if ground == Ground::Layout => {
            format!("U {:.4}  V {:.4}", at.x, at.y)
        }
        ("", Readout::Length(length)) if ground == Ground::Layout => format!("{length:.4}"),
        ("", Readout::Shift(at)) => {
            format!("X {:.2}  Y {:.2}  Z {:.2} cm", at.x, at.y, at.z)
        }
        ("", Readout::Length(length)) => format!("{length:.2} cm"),
        ("", Readout::Angle(angle)) => format!("{angle:.1}°"),
        ("", Readout::Factor(factor)) => format!("× {factor:.3}"),
        ("", Readout::Cuts(cuts)) => cuts.to_string(),
        (typed, _) => typed.to_owned(),
    };
    let hold = modal.hold().map(|hold| match hold {
        modeler_session::Hold::Axis(axis) => AXES[axis.min(2)].to_owned(),
        modeler_session::Hold::Plane(axis) => {
            let others = AXES.iter().enumerate().filter(|(index, _)| *index != axis);
            others.map(|(_, name)| *name).collect::<String>()
        }
    });
    let hints = match ground {
        Ground::Model => tr!("modeler.moving.hint"),
        Ground::Layout => tr!("modeler.moving.hint_layout"),
    };
    Some(
        container(
            column! {
                row! {
                    text(value).label().tabular().no_wrap();
                    hold.map(|hold| text(hold).label().color(palette().accent));
                }
                .gap(Space::SNUG);
                text(hints).caption().muted().no_wrap();
            }
            .gap(Space::TIGHT),
        )
        .padding(Space::SNUG)
        .glass()
        .radius(Corner::Panel)
        .any(),
    )
}
