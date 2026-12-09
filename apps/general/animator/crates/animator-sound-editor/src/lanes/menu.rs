use animator_sound::{Arrangement, ClipEdge, Fade, FadeShape, SoundClip, SoundEdit, SoundSetting};
use rikka_app::prelude::*;
use rikka_model::mmd::FRAMES_PER_SECOND;

use crate::editing::Reach;
use crate::geometry::{Frame, Target, volume_at};
use crate::gesture::VolumeEdit;
use crate::wording;

const GAIN_STEP: f32 = 0.5;

pub(crate) fn items(
    reach: Reach,
    arrangement: &Arrangement,
    frame: &Frame,
    target: Target,
    at: Point,
    pastes: bool,
) -> Vec<MenuItem> {
    let mut items = Vec::new();
    let clipped = matches!(target, Target::Clip { .. });
    if clipped {
        items.extend([
            menu_item(tr!("animator.sound.menu.cut"))
                .icon(MaterialSymbol::CONTENT_CUT)
                .on_press(reach.act(|editing| editing.cut_sound_clips())),
            menu_item(tr!("animator.sound.menu.copy"))
                .icon(MaterialSymbol::CONTENT_COPY)
                .on_press(reach.act(|editing| editing.copy_sound_clips())),
        ]);
    }
    if target.track().is_some() {
        items.push(
            menu_item(tr!("animator.sound.menu.paste"))
                .icon(MaterialSymbol::CONTENT_PASTE)
                .enabled(pastes)
                .on_press(reach.act(|editing| editing.paste_sound_clips())),
        );
    }
    if clipped {
        items.push(
            menu_item(tr!("animator.sound.menu.duplicate"))
                .icon(MaterialSymbol::CONTROL_POINT_DUPLICATE)
                .on_press(reach.act(|editing| editing.duplicate_sound_clips())),
        );
    }
    if target.track().is_some() {
        items.push(menu_separator());
    }
    match target {
        Target::Clip { clip, .. } => {
            if let Some((_, held)) = arrangement.clip(clip) {
                items.extend(clip_items(reach, held));
            }
        }
        Target::VolumeKey { track, frame: key } => {
            items.push(
                menu_item(tr!("animator.sound.menu.remove_key"))
                    .icon(MaterialSymbol::REMOVE)
                    .on_press(reach.act(move |editing| {
                        editing.edit_volume(track, VolumeEdit::Remove { frame: key });
                    })),
            );
        }
        Target::Volume { track, time } | Target::Lane { track, time } => {
            if let Some(index) = arrangement
                .tracks()
                .iter()
                .position(|held| held.id() == track)
            {
                let value = volume_at(frame.band(index), at.y);
                let key = (time * f64::from(FRAMES_PER_SECOND)).round().max(0.0) as u32;
                items.push(
                    menu_item(tr!("animator.sound.menu.add_key"))
                        .icon(MaterialSymbol::ADD_DIAMOND)
                        .on_press(reach.act(move |editing| {
                            editing.edit_volume(track, VolumeEdit::Add { frame: key, value });
                        })),
                );
            }
        }
        Target::Empty => {}
    }
    if let Some(track) = target.track() {
        let keyed = arrangement.track(track).is_some_and(|held| {
            !held
                .automation()
                .tracks()
                .keys(&SoundSetting::Volume)
                .is_empty()
        });
        items.push(
            menu_item(tr!("animator.sound.menu.clear_keys"))
                .enabled(keyed)
                .on_press(reach.act(move |editing| {
                    editing.clear_sound_levels(track, &[SoundSetting::Volume]);
                })),
        );
        items.push(menu_separator());
        items.push(
            menu_item(tr!("animator.sound.menu.remove_track"))
                .icon(MaterialSymbol::DELETE)
                .on_press(reach.act(move |editing| {
                    editing.edit_sound(SoundEdit::RemoveTrack(track));
                })),
        );
    }
    items.push(
        menu_item(tr!("animator.sound.add_track"))
            .icon(MaterialSymbol::ADD)
            .on_press(reach.act(|editing| editing.add_sound_track())),
    );
    items
}

fn clip_items(reach: Reach, clip: &SoundClip) -> Vec<MenuItem> {
    let id = clip.id();
    let shapes = FadeShape::ALL.map(wording::fade_shape);
    let fade_menu = |edge: ClipEdge, label: Label| {
        let fade = clip.fade(edge);
        let chosen = FadeShape::ALL.iter().position(|shape| *shape == fade.shape);
        menu_item(label).choices(
            shapes.clone(),
            chosen,
            reach.act_with(move |editing, index: usize| {
                let Some(shape) = FadeShape::ALL.get(index) else {
                    return;
                };
                editing.edit_sound(SoundEdit::Fade {
                    clip: id,
                    edge,
                    fade: Fade::new(fade.length, *shape),
                });
            }),
        )
    };
    let range = SoundClip::GAIN;
    vec![
        menu_item(tr!("animator.sound.menu.split"))
            .icon(MaterialSymbol::SPLITSCREEN_LEFT)
            .on_press(reach.act(|editing| editing.split_sound_clips())),
        menu_item(tr!("animator.sound.menu.delete"))
            .icon(MaterialSymbol::DELETE)
            .on_press(reach.act(|editing| editing.remove_sound_clips())),
        menu_separator(),
        fade_menu(ClipEdge::Start, tr!("animator.sound.menu.fade_in")),
        fade_menu(ClipEdge::End, tr!("animator.sound.menu.fade_out")),
        menu_slider(
            tr!("animator.sound.menu.gain"),
            clip.gain_db(),
            *range.start()..=*range.end(),
        )
        .step(GAIN_STEP)
        .on_change(reach.act_with(move |editing, gain_db: f32| {
            editing.tune_sound(SoundEdit::ClipGain { clip: id, gain_db });
        })),
        menu_separator(),
    ]
}
