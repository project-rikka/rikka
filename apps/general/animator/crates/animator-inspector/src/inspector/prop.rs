use animator_cast::{Cast, Prop, PropRole};
use animator_prop::{Anchor, Board, BuiltinModel, Holder, ItemAnchor, PropKind, PropSetting};
use animator_ui::{framed, key_controls, labelled, toggle};
use rikka_app::prelude::*;

use crate::{Desk, Reach};

#[derive(Clone, Debug, PartialEq)]
enum Choice {
    World,
    Figure(String),
    Item(String),
}

pub(super) fn prop(desk: Desk<'_>, role: PropRole) -> Option<Element> {
    let prop = desk.prop_of(role)?;
    let frame = desk.transport().frame();
    let title = match role {
        PropRole::Stage => text(prop.name.as_str()).bold().no_wrap().any(),
        PropRole::Item(_) => labelled(
            tr!("animator.placement.name"),
            text_field(desk.item_naming())
                .on_submit(desk.act(move |studio| studio.rename_item(role)))
                .on_blur(desk.act(move |studio| studio.rename_item(role)))
                .control_size(ControlSize::Small)
                .fill_width(),
            None,
        ),
    };
    let mut parts = vec![title];
    if let Some(BuiltinModel::Board(board)) = prop.builtin_model() {
        parts.extend(board_rows(desk, role, *board));
    }
    parts.extend(super::garment::rows(desk, &prop));
    parts.extend(
        prop.kind
            .settings()
            .iter()
            .filter(|setting| **setting != PropSetting::Visible)
            .map(|setting| number(desk, role, &prop, *setting, frame)),
    );
    if prop.kind.settings().contains(&PropSetting::Visible) {
        parts.push(visible(desk, role, &prop, frame));
    }
    if prop.kind == PropKind::Camera {
        parts.push(look_through(desk, &prop));
    }
    if prop.kind.attaches() {
        let anchor = prop.motion.anchor_at(frame as f32).cloned();
        parts.push(motion::unfold(
            "anchor-holder",
            holder_row(desk, role, &prop, anchor.as_ref(), frame),
        ));
        if let Some(bones) = anchor.and_then(|anchor| bone_row(desk, role, anchor)) {
            parts.push(motion::unfold("anchor-bone", bones));
        }
    }
    if let Some(screens) = super::screen::screens(desk, role, &prop) {
        parts.push(motion::unfold("screen", screens));
    }
    if let Some(device) = super::device::device(desk, role, &prop) {
        parts.push(motion::unfold("device", device));
    }
    Some(framed(parts))
}

fn keys(reach: Reach, role: PropRole, prop: &Prop, setting: PropSetting, frame: u32) -> Element {
    let tracks = prop.motion.tracks();
    key_controls(
        tracks.key(&setting, frame).is_some(),
        !tracks.keys(&setting).is_empty(),
        reach.act(move |studio| studio.key_prop(role, setting)),
        reach.act(move |studio| studio.clear_prop(role, &[setting])),
    )
}

fn number(
    desk: Desk<'_>,
    role: PropRole,
    prop: &Prop,
    setting: PropSetting,
    frame: u32,
) -> Element {
    let range = setting.range();
    let (step, decimals) = match setting {
        PropSetting::Pitch | PropSetting::Yaw | PropSetting::Roll | PropSetting::Fov => (1.0, 1),
        _ => (0.01, 3),
    };
    let value = desk
        .prop_value(role, prop, setting)
        .clamp(*range.start(), *range.end());
    labelled(
        animator_ui::prop_setting_label(setting),
        number_field(value)
            .range(range)
            .step(step)
            .decimals(decimals)
            .control_size(ControlSize::Small)
            .on_commit(desk.act_with(move |studio, value: f32| {
                studio.apply_prop(role, setting, value);
            }))
            .fill_width(),
        Some(keys(desk.reach(), role, prop, setting, frame)),
    )
}

fn visible(desk: Desk<'_>, role: PropRole, prop: &Prop, frame: u32) -> Element {
    let shown = desk.prop_value(role, prop, PropSetting::Visible) >= 0.5;
    labelled(
        animator_ui::prop_setting_label(PropSetting::Visible),
        switch(shown)
            .control_size(ControlSize::Small)
            .on_toggle(desk.act_with(move |studio, shown: bool| {
                studio.apply_prop(role, PropSetting::Visible, f32::from(u8::from(shown)));
            })),
        Some(keys(desk.reach(), role, prop, PropSetting::Visible, frame)),
    )
}

fn board_rows(desk: Desk<'_>, role: PropRole, board: Board) -> [Element; 2] {
    let side = |label: Label, value: f32, resized: fn(Board, f32) -> Board| {
        labelled(
            label,
            number_field(value)
                .range(Board::SIZES)
                .step(0.01)
                .decimals(3)
                .control_size(ControlSize::Small)
                .on_commit(desk.act_with(move |studio, value: f32| {
                    studio.resize_board(role, resized(board, value));
                }))
                .fill_width(),
            None,
        )
    };
    [
        side(tr!("animator.board.width"), board.width, |board, width| {
            Board { width, ..board }
        }),
        side(
            tr!("animator.board.height"),
            board.height,
            |board, height| Board { height, ..board },
        ),
    ]
}

fn look_through(desk: Desk<'_>, prop: &Prop) -> Element {
    let id = prop.id;
    toggle(
        tr!("animator.camera_item.look_through"),
        desk.looking_through() == Some(id),
        desk.act_with(move |studio, on: bool| studio.look_through(on.then_some(id))),
    )
    .any()
}

fn choices(cast: &Cast, prop: &Prop) -> Vec<Choice> {
    std::iter::once(Choice::World)
        .chain(
            cast.figures()
                .iter()
                .map(|figure| Choice::Figure(figure.name.clone())),
        )
        .chain(
            cast.items()
                .iter()
                .filter(|track| track.prop.id != prop.id)
                .map(|track| Choice::Item(track.prop.name.clone())),
        )
        .collect()
}

fn choice_of(anchor: Option<&Holder>) -> Choice {
    match anchor {
        None => Choice::World,
        Some(Holder::Figure(anchor)) => Choice::Figure(anchor.figure.clone()),
        Some(Holder::Item(anchor)) => Choice::Item(anchor.item.clone()),
    }
}

fn holder_row(
    desk: Desk<'_>,
    role: PropRole,
    prop: &Prop,
    anchor: Option<&Holder>,
    frame: u32,
) -> Element {
    let offered = choices(desk.cast(), prop);
    let chosen = offered
        .iter()
        .position(|choice| *choice == choice_of(anchor));
    let options = offered.iter().map(|choice| match choice {
        Choice::World => tr!("animator.placement.world"),
        Choice::Figure(name) => Label::from(name.as_str()),
        Choice::Item(name) => tr!("animator.placement.item", name = name.as_str()),
    });
    let labels: Vec<Label> = options.collect();
    let anchors = prop.motion.anchors();
    let reach = desk.reach();
    let held_bone = anchor.and_then(Holder::bone).map(str::to_owned);
    labelled(
        animator_ui::anchor_label(),
        combo(chosen)
            .options(labels)
            .on_select(desk.act_with(move |studio, index: usize| {
                let Some(choice) = offered.get(index) else {
                    return;
                };
                let holder = holder_for(studio.cast(), choice, held_bone.as_deref());
                studio.attach_prop(role, holder);
            }))
            .focusless()
            .control_size(ControlSize::Small)
            .fill_width(),
        Some(key_controls(
            anchors.key(&(), frame).is_some(),
            !anchors.is_empty(),
            reach.act(move |studio| studio.key_anchor(role)),
            reach.act(move |studio| studio.clear_anchor(role)),
        )),
    )
}

fn holder_for(cast: &Cast, choice: &Choice, held: Option<&str>) -> Option<Holder> {
    match choice {
        Choice::World => None,
        Choice::Figure(name) => {
            let figure = cast.figures().iter().find(|figure| figure.name == *name)?;
            let bones = figure.skeleton.bones();
            let bone = held
                .and_then(|held| bones.iter().find(|bone| bone.name == held))
                .or_else(|| bones.first())?;
            Some(Holder::Figure(Anchor {
                figure: figure.name.clone(),
                bone: bone.name.clone(),
            }))
        }
        Choice::Item(name) => Some(Holder::item(name.clone(), None)),
    }
}

fn bone_row(desk: Desk<'_>, role: PropRole, anchor: Holder) -> Option<Element> {
    match anchor {
        Holder::Figure(anchor) => Some(figure_bone_row(desk, role, anchor)),
        Holder::Item(anchor) => item_bone_row(desk, role, anchor),
    }
}

fn figure_bone_row(desk: Desk<'_>, role: PropRole, anchor: Anchor) -> Element {
    let Some(figure) = desk
        .cast()
        .figures()
        .iter()
        .find(|figure| figure.name == anchor.figure)
    else {
        return labelled(
            tr!("animator.placement.bone"),
            text(anchor.bone.as_str()).caption().no_wrap(),
            None,
        );
    };
    let bones = figure.skeleton.bones();
    let chosen = bones.iter().position(|bone| bone.name == anchor.bone);
    let figure_name = anchor.figure.clone();
    labelled(
        tr!("animator.placement.bone"),
        combo(chosen)
            .options(bones.iter().map(|bone| Label::from(bone.name.as_str())))
            .on_select(desk.act_with(move |studio, index: usize| {
                let bone = studio
                    .cast()
                    .figures()
                    .iter()
                    .find(|figure| figure.name == figure_name)
                    .and_then(|figure| figure.skeleton.bone(index))
                    .map(|bone| bone.name.clone());
                if let Some(bone) = bone {
                    studio.attach_prop(
                        role,
                        Some(Holder::Figure(Anchor {
                            figure: figure_name.clone(),
                            bone,
                        })),
                    );
                }
            }))
            .focusless()
            .control_size(ControlSize::Small)
            .fill_width(),
        None,
    )
}

fn item_bone_row(desk: Desk<'_>, role: PropRole, anchor: ItemAnchor) -> Option<Element> {
    let holder = desk.cast().item_named(&anchor.item)?;
    let bones: Vec<String> = holder.prop.bone_names().map(str::to_owned).collect();
    if bones.is_empty() {
        return None;
    }
    let chosen = match &anchor.bone {
        None => Some(0),
        Some(bone) => bones.iter().position(|held| held == bone).map(|at| at + 1),
    };
    let options = std::iter::once(tr!("animator.placement.whole_item"))
        .chain(bones.iter().map(|bone| Label::from(bone.as_str())));
    let item = anchor.item.clone();
    Some(labelled(
        tr!("animator.placement.bone"),
        combo(chosen)
            .options(options)
            .on_select(desk.act_with(move |studio, index: usize| {
                let bone = index.checked_sub(1).and_then(|at| bones.get(at)).cloned();
                studio.attach_prop(role, Some(Holder::item(item.clone(), bone)));
            }))
            .focusless()
            .control_size(ControlSize::Small)
            .fill_width(),
        None,
    ))
}
