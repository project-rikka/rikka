use animator_cast::{Cast, Figure, FigureId, MmdPlace, Skeleton};
use animator_motion::{OutsideParent, ParentSubject};
use animator_prop::Anchor;
use animator_ui::{framed, glyph, heading, labelled};
use rikka_app::prelude::*;
use rikka_model::NodeId;
use rikka_model::glam::Vec3;

use crate::outside_editing::OutsidePick;
use crate::{Desk, Studio};

const UNSHOWN: &str = "------";
const POSITION_DECIMALS: usize = 2;
const ANGLE_DECIMALS: usize = 1;

pub(super) fn outside_parents(desk: Desk<'_>, id: FigureId) -> Option<Element> {
    let figure = desk.cast().figure(id)?;
    let frame = desk.transport().frame();
    let subjects = subjects_of(&figure.skeleton);
    let subject = shown_subject(desk, figure, &subjects);
    let draft = desk.controls().outside_draft(id, frame);
    let parent = draft
        .and_then(|draft| draft.parent(&subject))
        .unwrap_or_else(|| figure.take.outside_parent_at(&subject, frame as f32))
        .clone();
    let pending = draft.is_some_and(|draft| draft.differs_from(&figure.take));
    let register = button(text(tr!("animator.outside.register")).caption().no_wrap())
        .small()
        .focusless()
        .on_press({
            let subject = subject.clone();
            desk.act(move |studio| studio.register_outside_parents(id, subject.clone()))
        });
    let register = match pending {
        true => register.primary(),
        false => register.secondary(),
    };
    let mut parts = vec![
        heading(animator_ui::outside_parent_label()),
        subject_row(desk, id, &subjects, &subject),
        labelled(
            tr!("animator.outside.model"),
            model_picker(desk, id, &subject, &parent),
            None,
        ),
        labelled(
            tr!("animator.outside.parent_bone"),
            bone_picker(desk, id, &subject, &parent),
            None,
        ),
        trailing(register),
        rule().any(),
    ];
    parts.extend(relative_place(desk, figure, &subject, &parent));
    Some(framed(parts))
}

pub(super) fn follow(desk: Desk<'_>) -> Element {
    let follow = desk.current_follow();
    let figures = desk.cast().figures();
    let chosen = follow
        .as_ref()
        .and_then(|anchor| {
            figures
                .iter()
                .position(|figure| figure.name == anchor.figure)
        })
        .map_or(0, |at| at + 1);
    let options = std::iter::once(tr!("animator.outside.none")).chain(
        figures
            .iter()
            .map(|figure| Label::from(figure.name.as_str())),
    );
    let followed = follow.as_ref().map(|anchor| anchor.figure.clone());
    let bone = match &follow {
        Some(anchor) => follow_bones(desk, anchor),
        None => unpicked(UNSHOWN),
    };
    framed(vec![
        heading(animator_ui::follow_label()),
        labelled(
            tr!("animator.outside.figure"),
            combo(Some(chosen))
                .options(options)
                .on_select(desk.act_with(move |studio, index: usize| {
                    let anchor = index
                        .checked_sub(1)
                        .and_then(|at| studio.cast().figures().get(at))
                        .and_then(|figure| first_parent(figure, None));
                    studio.follow_bone(anchor);
                }))
                .focusless()
                .control_size(ControlSize::Small)
                .fill_width(),
            None,
        ),
        labelled(
            tr!("animator.outside.bone"),
            motion::swap(followed, bone),
            None,
        ),
    ])
}

fn subjects_of(skeleton: &Skeleton) -> Vec<ParentSubject> {
    std::iter::once(ParentSubject::Root)
        .chain(
            skeleton
                .outside_parented()
                .map(|bone| ParentSubject::Bone(bone.name.clone())),
        )
        .collect()
}

fn shown_subject(desk: Desk<'_>, figure: &Figure, subjects: &[ParentSubject]) -> ParentSubject {
    let hint = offered_hint(desk, subjects);
    let picked = desk.controls().outside_pick.as_ref().filter(|pick| {
        pick.figure == figure.id && pick.beside == hint && subjects.contains(&pick.subject)
    });
    match picked {
        Some(pick) => pick.subject.clone(),
        None => hint
            .or_else(|| subjects.get(1).cloned())
            .unwrap_or(ParentSubject::Root),
    }
}

fn offered_hint(desk: Desk<'_>, subjects: &[ParentSubject]) -> Option<ParentSubject> {
    desk.chosen_parent_subject()
        .filter(|subject| subjects.contains(subject))
}

fn subject_row(
    desk: Desk<'_>,
    id: FigureId,
    subjects: &[ParentSubject],
    subject: &ParentSubject,
) -> Element {
    let at = subjects
        .iter()
        .position(|offered| offered == subject)
        .unwrap_or(0);
    let hint = offered_hint(desk, subjects);
    let picking = |to: usize| {
        let subject = subjects[to].clone();
        let hint = hint.clone();
        desk.act(move |studio| pick_subject(studio, id, subject.clone(), hint.clone()))
    };
    let last = subjects.len() - 1;
    let previous = glyph(MaterialSymbol::CHEVRON_LEFT)
        .ghost()
        .enabled(at > 0)
        .on_press(picking(at.saturating_sub(1)))
        .tooltip(tr!("animator.outside.previous"));
    let next = glyph(MaterialSymbol::CHEVRON_RIGHT)
        .ghost()
        .enabled(at < last)
        .on_press(picking((at + 1).min(last)))
        .tooltip(tr!("animator.outside.next"));
    let options = subjects.iter().map(|offered| match offered {
        ParentSubject::Root => animator_ui::root_label(),
        ParentSubject::Bone(name) => Label::from(name.as_str()),
    });
    let offered = subjects.to_vec();
    let chooser = combo(Some(at))
        .options(options)
        .on_select(desk.act_with(move |studio, index: usize| {
            if let Some(subject) = offered.get(index) {
                pick_subject(studio, id, subject.clone(), hint.clone());
            }
        }))
        .focusless()
        .control_size(ControlSize::Small)
        .fill_width();
    labelled(
        tr!("animator.outside.subject"),
        row_of([
            previous.any(),
            container(chooser).grow(1.0).any(),
            next.any(),
        ])
        .gap(Space::NONE)
        .align_items(Align::Center)
        .fill_width(),
        None,
    )
}

fn pick_subject(
    studio: &mut dyn Studio,
    figure: FigureId,
    subject: ParentSubject,
    beside: Option<ParentSubject>,
) {
    studio.controls_mut().outside_pick = Some(OutsidePick {
        figure,
        subject,
        beside,
    });
}

fn model_picker(
    desk: Desk<'_>,
    id: FigureId,
    subject: &ParentSubject,
    parent: &OutsideParent,
) -> impl View {
    let frame = desk.transport().frame();
    let figures = desk.cast().figures();
    let chosen = match parent {
        OutsideParent::Unset => 0,
        OutsideParent::Ground => 1,
        OutsideParent::Bone(anchor) => figures
            .iter()
            .position(|figure| figure.name == anchor.figure)
            .map_or(0, |at| at + 2),
    };
    let options = [tr!("animator.outside.none"), tr!("animator.outside.ground")]
        .into_iter()
        .chain(figures.iter().map(|figure| match figure.id == id {
            true => Label::from(format!("({})", figure.name)),
            false => Label::from(figure.name.as_str()),
        }));
    let subject = subject.clone();
    combo(Some(chosen))
        .options(options)
        .on_select(desk.act_with(move |studio, index: usize| {
            let parent = match index {
                0 => Some(OutsideParent::Unset),
                1 => Some(OutsideParent::Ground),
                _ => carried_by(studio.cast(), id, &subject, index - 2).map(OutsideParent::Bone),
            };
            if let Some(parent) = parent {
                studio
                    .controls_mut()
                    .draft_outside_parent(id, frame, subject.clone(), parent);
            }
        }))
        .focusless()
        .control_size(ControlSize::Small)
        .fill_width()
}

fn carried_by(cast: &Cast, id: FigureId, subject: &ParentSubject, at: usize) -> Option<Anchor> {
    let carrier = cast.figures().get(at)?;
    first_parent(carrier, below_subject(id, subject, carrier))
}

fn first_parent(carrier: &Figure, below: Option<NodeId>) -> Option<Anchor> {
    let bone = parent_bones(carrier, below).next()?;
    Some(Anchor {
        figure: carrier.name.clone(),
        bone: bone.to_owned(),
    })
}

fn below_subject(id: FigureId, subject: &ParentSubject, carrier: &Figure) -> Option<NodeId> {
    (carrier.id == id)
        .then(|| {
            carrier
                .skeleton
                .named(subject.bone()?)
                .map(|bone| bone.node)
        })
        .flatten()
}

fn parent_bones(carrier: &Figure, below: Option<NodeId>) -> impl Iterator<Item = &str> {
    carrier
        .skeleton
        .parenting()
        .filter(move |bone| below.is_none_or(|node| !carrier.skeleton.holds_below(node, bone.node)))
        .map(|bone| bone.name.as_str())
}

fn bone_picker(
    desk: Desk<'_>,
    id: FigureId,
    subject: &ParentSubject,
    parent: &OutsideParent,
) -> Element {
    let anchored = parent.anchor().map(|anchor| anchor.figure.clone());
    let picker = match parent.anchor() {
        Some(anchor) => carrier_bones(desk, id, subject, anchor),
        None => unpicked(UNSHOWN),
    };
    motion::swap(anchored, picker)
}

fn unpicked(shown: &str) -> Element {
    combo(Some(0))
        .options([Label::from(shown)])
        .enabled(false)
        .focusless()
        .control_size(ControlSize::Small)
        .fill_width()
        .any()
}

fn carrier_bones(
    desk: Desk<'_>,
    id: FigureId,
    subject: &ParentSubject,
    anchor: &Anchor,
) -> Element {
    let frame = desk.transport().frame();
    let chosen = subject.clone();
    anchored_bones(
        desk,
        anchor,
        |carrier| owned(parent_bones(carrier, below_subject(id, subject, carrier))),
        move |studio, anchor| {
            studio.controls_mut().draft_outside_parent(
                id,
                frame,
                chosen.clone(),
                OutsideParent::Bone(anchor),
            );
        },
    )
}

fn owned<'a>(names: impl Iterator<Item = &'a str>) -> Vec<String> {
    names.map(str::to_owned).collect()
}

fn anchored_bones(
    desk: Desk<'_>,
    anchor: &Anchor,
    offered: impl FnOnce(&Figure) -> Vec<String>,
    choose: impl Fn(&mut dyn Studio, Anchor) + 'static,
) -> Element {
    let Some(figure) = desk
        .cast()
        .figures()
        .iter()
        .find(|figure| figure.name == anchor.figure)
    else {
        return unpicked(&anchor.bone);
    };
    let bones = offered(figure);
    let chosen = bones.iter().position(|bone| *bone == anchor.bone);
    let options: Vec<Label> = bones
        .iter()
        .map(|bone| Label::from(bone.as_str()))
        .collect();
    let figure_name = anchor.figure.clone();
    combo(chosen)
        .options(options)
        .on_select(desk.act_with(move |studio, index: usize| {
            if let Some(bone) = bones.get(index) {
                choose(
                    studio,
                    Anchor {
                        figure: figure_name.clone(),
                        bone: bone.clone(),
                    },
                );
            }
        }))
        .focusless()
        .control_size(ControlSize::Small)
        .fill_width()
        .any()
}

fn relative_place(
    desk: Desk<'_>,
    figure: &Figure,
    subject: &ParentSubject,
    parent: &OutsideParent,
) -> Vec<Element> {
    let id = figure.id;
    let bone = subject.bone().map(str::to_owned);
    let place = bone
        .as_deref()
        .filter(|_| !desk.transport().is_playing())
        .and_then(|bone| desk.relative_place(id, bone, parent));
    let keyable = bone
        .as_deref()
        .and_then(|bone| figure.skeleton.named(bone))
        .is_some_and(|bone| !bone.driven);
    let parent = parent.clone();
    let register = button(text(tr!("animator.outside.frame")).caption().no_wrap())
        .small()
        .focusless()
        .secondary()
        .enabled(place.is_some() && keyable)
        .on_press(desk.act(move |studio| {
            if let Some(bone) = &bone {
                studio.register_relative_place(id, bone.clone(), parent.clone());
            }
        }));
    vec![
        text(tr!("animator.outside.relative"))
            .caption()
            .muted()
            .no_wrap()
            .any(),
        place_row(
            tr!("animator.outside.position"),
            place.map(|place| place.position),
            POSITION_DECIMALS,
        ),
        place_row(
            tr!("animator.outside.rotation"),
            place.map(|place: MmdPlace| place.angles),
            ANGLE_DECIMALS,
        ),
        trailing(register),
    ]
}

fn place_row(label: Label, values: Option<Vec3>, decimals: usize) -> Element {
    let cells = [("X", 0), ("Y", 1), ("Z", 2)].map(|(axis, at)| {
        row_of([
            text(axis).caption().muted().no_wrap().any(),
            readout(values.map(|values| values[at]), decimals),
        ])
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .grow(1.0)
        .any()
    });
    labelled(label, row_of(cells).gap(Space::SNUG).fill_width(), None)
}

fn readout(value: Option<f32>, decimals: usize) -> Element {
    let scale = 10f32.powi(decimals as i32);
    let shown = value.map(|value| (value * scale).round() / scale + 0.0);
    let face = match shown {
        Some(shown) => text(format!("{shown:.decimals$}"))
            .caption()
            .no_wrap()
            .odometer(Counting::Value(f64::from(shown)))
            .any(),
        None => text(UNSHOWN).caption().muted().no_wrap().any(),
    };
    motion::swap(shown.is_some(), face)
}

fn trailing(control: impl View) -> Element {
    row_of([spacer().grow(1.0).any(), control.any()])
        .align_items(Align::Center)
        .fill_width()
        .any()
}

fn follow_bones(desk: Desk<'_>, anchor: &Anchor) -> Element {
    anchored_bones(
        desk,
        anchor,
        |figure| owned(parent_bones(figure, None)),
        |studio, anchor| studio.follow_bone(Some(anchor)),
    )
}
