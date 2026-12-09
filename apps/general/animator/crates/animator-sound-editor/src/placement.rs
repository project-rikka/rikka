use animator_cast::Cast;
use animator_prop::Anchor;
use animator_sound::{
    Attenuation, AttenuationChange, DISTANCES, DistanceModel, Placement, ROLLOFFS, SoundEdit,
    SoundSetting, SoundTrack, Source, TrackId,
};
use animator_ui::{framed, key_controls, labelled};
use rikka_app::prelude::*;

use crate::editing::{Desk, Reach, SoundEditing};
use crate::pad::{Levels, Pad};
use crate::wording;

const FAN_HEIGHT: f32 = 130.0;
const RADAR: f32 = 220.0;
const MODELS: [DistanceModel; 3] = [
    DistanceModel::Inverse,
    DistanceModel::Linear,
    DistanceModel::Exponential,
];

pub fn placement(desk: Desk<'_>) -> Option<Element> {
    let id = desk.chosen_track()?;
    let track = desk.sound().track(id)?;
    let frame = desk.transport().frame();
    let spatial = track.placement().is_spatial();
    let mut parts = vec![
        text(track.name()).bold().no_wrap().any(),
        labelled(
            tr!("animator.sound.mode"),
            segmented(usize::from(spatial))
                .segments([tr!("animator.sound.stereo"), tr!("animator.sound.spatial")])
                .control_size(ControlSize::Small)
                .on_select(desk.act_with(move |editing, index: usize| {
                    set_mode(editing, id, index == 1);
                }))
                .fill_width(),
            None,
        ),
    ];
    let body = match track.placement() {
        Placement::Stereo(_) => stereo(desk, track, frame),
        Placement::Spatial(spatial) => self::spatial(desk, track, &spatial.source, frame),
    };
    parts.push(motion::swap(spatial, body));
    parts.push(attenuation(
        desk.reach(),
        id,
        track.placement().attenuation(),
    ));
    Some(framed(parts))
}

pub(crate) fn set_mode(editing: &mut dyn SoundEditing, id: TrackId, spatial: bool) {
    let Some(track) = editing.sound().track(id) else {
        return;
    };
    let placement = match (track.placement(), spatial) {
        (Placement::Stereo(_), true) => track.placement().to_spatial(Source::Free),
        (Placement::Spatial(_), false) => track.placement().to_stereo(),
        _ => return,
    };
    editing.edit_sound(SoundEdit::Place {
        track: id,
        placement,
    });
}

fn stereo(desk: Desk<'_>, track: &SoundTrack, frame: u32) -> Element {
    let id = track.id();
    let attenuation = *track.placement().attenuation();
    let pad = Pad::fan(
        desk.sound_level(id, SoundSetting::Pan),
        desk.sound_level(id, SoundSetting::Distance),
        attenuation,
        desk.act_with(move |editing, levels: Levels| editing.draft_sound_levels(id, &levels)),
        desk.act_with(move |editing, levels: Levels| editing.apply_sound_levels(id, &levels)),
    )
    .caption(tr!("animator.sound.front"));
    column_of([
        Element::new(pad)
            .width(RADAR)
            .height(FAN_HEIGHT)
            .align_self(Align::Center),
        slider_row(desk, track, SoundSetting::Volume, frame),
        slider_row(desk, track, SoundSetting::Pan, frame),
        number_row(desk, track, SoundSetting::Distance, frame),
    ])
    .gap(Space::TIGHT)
    .fill_width()
    .any()
}

fn spatial(desk: Desk<'_>, track: &SoundTrack, source: &Source, frame: u32) -> Element {
    let id = track.id();
    let attenuation = *track.placement().attenuation();
    let pad = Pad::radar(
        desk.sound_level(id, SoundSetting::X),
        desk.sound_level(id, SoundSetting::Z),
        attenuation,
        desk.act_with(move |editing, levels: Levels| editing.draft_sound_levels(id, &levels)),
        desk.act_with(move |editing, levels: Levels| editing.apply_sound_levels(id, &levels)),
    )
    .caption(match source {
        Source::Free => tr!("animator.sound.top_view"),
        _ => tr!("animator.sound.around_holder"),
    });
    let mut parts = vec![source_row(desk, id, source)];
    if let Source::Bone(anchor) = source {
        parts.push(motion::unfold("sound-bone", bone_row(desk, id, anchor)));
    }
    parts.push(
        Element::new(pad)
            .width(RADAR)
            .height(RADAR)
            .align_self(Align::Center),
    );
    parts.push(slider_row(desk, track, SoundSetting::Volume, frame));
    parts.extend(
        SoundSetting::POSITION
            .into_iter()
            .map(|setting| number_row(desk, track, setting, frame)),
    );
    column_of(parts).gap(Space::TIGHT).fill_width().any()
}

fn keys(reach: Reach, track: &SoundTrack, setting: SoundSetting, frame: u32) -> Element {
    let id = track.id();
    let tracks = track.automation().tracks();
    key_controls(
        tracks.key(&setting, frame).is_some(),
        !tracks.keys(&setting).is_empty(),
        reach.act(move |editing| editing.key_sound_level(id, setting)),
        reach.act(move |editing| editing.clear_sound_levels(id, &[setting])),
    )
}

fn slider_row(desk: Desk<'_>, track: &SoundTrack, setting: SoundSetting, frame: u32) -> Element {
    let id = track.id();
    let range = setting.range();
    let value = desk
        .sound_level(id, setting)
        .clamp(*range.start(), *range.end());
    labelled(
        animator_ui::sound_setting_label(setting),
        slider(value)
            .range(range)
            .control_size(ControlSize::Small)
            .on_change(desk.act_with(move |editing, value: f32| {
                editing.draft_sound_levels(id, &[(setting, value)]);
            }))
            .on_commit(desk.act_with(move |editing, value: f32| {
                editing.apply_sound_levels(id, &[(setting, value)]);
            }))
            .tooltip(wording::level(setting, value))
            .fill_width(),
        Some(keys(desk.reach(), track, setting, frame)),
    )
}

fn number_row(desk: Desk<'_>, track: &SoundTrack, setting: SoundSetting, frame: u32) -> Element {
    let id = track.id();
    let range = setting.range();
    let value = desk
        .sound_level(id, setting)
        .clamp(*range.start(), *range.end());
    labelled(
        animator_ui::sound_setting_label(setting),
        number_field(value)
            .range(range)
            .step(0.05)
            .decimals(2)
            .unit(tr!("animator.sound.metres"))
            .control_size(ControlSize::Small)
            .on_commit(desk.act_with(move |editing, value: f32| {
                editing.apply_sound_levels(id, &[(setting, value)]);
            }))
            .fill_width(),
        Some(keys(desk.reach(), track, setting, frame)),
    )
}

fn sources(cast: &Cast) -> Vec<(Source, Label)> {
    let mut options = vec![(Source::Free, tr!("animator.sound.source.free"))];
    for figure in cast.figures() {
        let bone = figure
            .skeleton
            .bones()
            .first()
            .map(|bone| bone.name.clone())
            .unwrap_or_default();
        options.push((
            Source::Bone(Anchor {
                figure: figure.name.clone(),
                bone,
            }),
            Label::from(figure.name.as_str()),
        ));
    }
    if let Some(stage) = cast.stage() {
        options.push((Source::Stage, wording::stage_source(&stage.prop.name)));
    }
    for accessory in cast.accessories() {
        options.push((
            Source::Accessory {
                name: accessory.prop.name.clone(),
            },
            Label::from(accessory.prop.name.as_str()),
        ));
    }
    options
}

fn same_holder(one: &Source, two: &Source) -> bool {
    match (one, two) {
        (Source::Bone(one), Source::Bone(two)) => one.figure == two.figure,
        (one, two) => one == two,
    }
}

fn source_row(desk: Desk<'_>, id: TrackId, source: &Source) -> Element {
    let options = sources(desk.cast());
    let chosen = options
        .iter()
        .position(|(option, _)| same_holder(option, source));
    let labels: Vec<Label> = options.iter().map(|(_, label)| label.clone()).collect();
    labelled(
        tr!("animator.sound.follows"),
        combo(chosen)
            .options(labels)
            .on_select(desk.act_with(move |editing, index: usize| {
                let Some((source, _)) = sources(editing.cast()).into_iter().nth(index) else {
                    return;
                };
                place_source(editing, id, source);
            }))
            .focusless()
            .control_size(ControlSize::Small)
            .fill_width(),
        None,
    )
}

fn bone_row(desk: Desk<'_>, id: TrackId, anchor: &Anchor) -> Element {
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
            .on_select(desk.act_with(move |editing, index: usize| {
                let bone = editing
                    .cast()
                    .figures()
                    .iter()
                    .find(|figure| figure.name == figure_name)
                    .and_then(|figure| figure.skeleton.bone(index))
                    .map(|bone| bone.name.clone());
                if let Some(bone) = bone {
                    let anchor = Anchor {
                        figure: figure_name.clone(),
                        bone,
                    };
                    place_source(editing, id, Source::Bone(anchor));
                }
            }))
            .focusless()
            .control_size(ControlSize::Small)
            .fill_width(),
        None,
    )
}

fn place_source(editing: &mut dyn SoundEditing, id: TrackId, source: Source) {
    let Some(track) = editing.sound().track(id) else {
        return;
    };
    let placement = track.placement().to_spatial(source);
    editing.edit_sound(SoundEdit::Place {
        track: id,
        placement,
    });
}

fn attenuation(reach: Reach, id: TrackId, attenuation: &Attenuation) -> Element {
    let attenuation = *attenuation;
    let set = move |editing: &mut dyn SoundEditing, change: AttenuationChange| {
        let Some(track) = editing.sound().track(id) else {
            return;
        };
        let Ok(changed) = change.applied_to(track.placement().attenuation()) else {
            return;
        };
        let placement = track.placement().with_attenuation(changed);
        editing.edit_sound(SoundEdit::Place {
            track: id,
            placement,
        });
    };
    let chosen = MODELS
        .iter()
        .position(|model| *model == attenuation.model());
    column_of([
        text(tr!("animator.sound.attenuation"))
            .bold()
            .no_wrap()
            .any(),
        labelled(
            tr!("animator.sound.distance_model"),
            combo(chosen)
                .options(MODELS.map(wording::distance_model))
                .on_select(reach.act_with(move |editing, index: usize| {
                    if let Some(model) = MODELS.get(index).copied() {
                        set(
                            editing,
                            AttenuationChange {
                                model: Some(model),
                                ..AttenuationChange::default()
                            },
                        );
                    }
                }))
                .focusless()
                .control_size(ControlSize::Small)
                .fill_width(),
            None,
        ),
        labelled(
            tr!("animator.sound.reference"),
            number_field(attenuation.reference_distance())
                .range(DISTANCES)
                .step(0.1)
                .decimals(2)
                .unit(tr!("animator.sound.metres"))
                .control_size(ControlSize::Small)
                .on_commit(reach.act_with(move |editing, value: f32| {
                    set(
                        editing,
                        AttenuationChange {
                            reference: Some(value),
                            ..AttenuationChange::default()
                        },
                    );
                }))
                .fill_width(),
            None,
        ),
        labelled(
            tr!("animator.sound.maximum"),
            number_field(attenuation.maximum_distance())
                .range(DISTANCES)
                .step(1.0)
                .decimals(1)
                .unit(tr!("animator.sound.metres"))
                .control_size(ControlSize::Small)
                .on_commit(reach.act_with(move |editing, value: f32| {
                    set(
                        editing,
                        AttenuationChange {
                            maximum: Some(value),
                            ..AttenuationChange::default()
                        },
                    );
                }))
                .fill_width(),
            None,
        ),
        labelled(
            tr!("animator.sound.rolloff"),
            number_field(attenuation.rolloff())
                .range(ROLLOFFS)
                .step(0.1)
                .decimals(2)
                .control_size(ControlSize::Small)
                .on_commit(reach.act_with(move |editing, value: f32| {
                    set(
                        editing,
                        AttenuationChange {
                            rolloff: Some(value),
                            ..AttenuationChange::default()
                        },
                    );
                }))
                .fill_width(),
            None,
        ),
    ])
    .gap(Space::TIGHT)
    .fill_width()
    .any()
}
