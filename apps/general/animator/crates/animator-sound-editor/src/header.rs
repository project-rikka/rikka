use std::sync::Arc;

use animator_sound::{SoundEdit, SoundSetting, SoundTrack, TrackId};
use animator_timeline::NAMES_WIDTH;
use animator_transport::Transport;
use animator_ui::choice;
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::board::SoundBoard;
use crate::editing::{Desk, Reach, SoundEditing};
use crate::geometry::TRACK_HEIGHT;
use crate::meter::Meter;
use crate::pad::{Levels, Pad};
use crate::placement::set_mode;
use crate::reorder::Handle;
use crate::wording;
use animator_ui::track_tint as tint;

const PAD: f32 = 58.0;
const METER: f32 = 6.0;
const INSET: f32 = 6.0;
const ROW: f32 = 24.0;
const STRIPE: f32 = 3.0;

#[derive(Clone, Debug, PartialEq)]
struct Shown {
    track: Arc<SoundTrack>,
    volume: f32,
    pan: f32,
    distance: f32,
    x: f32,
    z: f32,
}

pub(crate) fn headers(desk: Desk<'_>) -> Element {
    let shown: Vec<Shown> = desk
        .sound()
        .tracks()
        .iter()
        .map(|track| {
            let id = track.id();
            let level = |setting| desk.sound_level(id, setting);
            Shown {
                track: Arc::clone(track),
                volume: level(SoundSetting::Volume),
                pan: level(SoundSetting::Pan),
                distance: level(SoundSetting::Distance),
                x: level(SoundSetting::X),
                z: level(SoundSetting::Z),
            }
        })
        .collect();
    let chosen = desk.chosen_track();
    let board = desk.sound_board().clone();
    let transport = desk.transport().clone();
    let reach = desk.reach();
    live_observed(move || {
        let top = board.top();
        let reorder = board.reorder();
        let renaming = board.renaming();
        let count = shown.len();
        let ids: Vec<TrackId> = shown.iter().map(|shown| shown.track.id()).collect();
        let rows: Vec<Element> = shown
            .iter()
            .enumerate()
            .map(|(index, shown)| {
                let id = shown.track.id();
                let lift = reorder.map_or(0.0, |reorder| reorder.offset(&ids, index));
                let header = header(
                    reach,
                    &board,
                    &transport,
                    shown,
                    index,
                    count,
                    chosen == Some(id),
                    renaming
                        .as_ref()
                        .filter(|(track, _)| *track == id)
                        .map(|(_, name)| name),
                );
                let follows = reorder.is_some_and(|reorder| reorder.track == id);
                let header = header.offset(0.0, lift).animate(match follows {
                    true => following(),
                    false => Motion::Standard,
                });
                motion::unfold(("sound-track", id.number()), header)
            })
            .collect();
        container(column_of(rows).width(NAMES_WIDTH))
            .offset(0.0, -top)
            .width(NAMES_WIDTH)
    })
    .width(NAMES_WIDTH)
    .fill_height()
    .build()
}

#[allow(clippy::too_many_arguments)]
fn header(
    reach: Reach,
    board: &SoundBoard,
    transport: &Transport,
    shown: &Shown,
    index: usize,
    count: usize,
    chosen: bool,
    renaming: Option<&TextDocument>,
) -> impl View {
    let track = &shown.track;
    let id = track.id();
    let palette = palette();
    let background = match chosen {
        true => palette.accent.scale_alpha(0.14),
        false => palette.surface_variant,
    };
    let name: Element = match renaming {
        Some(document) => text_field(document)
            .control_size(ControlSize::Small)
            .autofocus(true)
            .on_submit(reach.act(finish_renaming))
            .on_blur(reach.act(finish_renaming))
            .grow(1.0)
            .any(),
        None => container(text(track.name()).caption().bold().no_wrap())
            .on_press(reach.act(move |editing| editing.choose_track(id)))
            .focusless()
            .grow(1.0)
            .any(),
    };
    let rename_board = board.clone();
    let rename_title = track.name().to_owned();
    let name = context_area(name, move || {
        let board = rename_board.clone();
        let title = rename_title.clone();
        vec![
            menu_item(tr!("animator.sound.menu.rename"))
                .icon(MaterialSymbol::EDIT)
                .on_press(move || board.start_renaming(id, &title)),
            menu_item(tr!("animator.sound.menu.remove_track"))
                .icon(MaterialSymbol::DELETE)
                .on_press(reach.act(move |editing| {
                    editing.edit_sound(SoundEdit::RemoveTrack(id));
                })),
        ]
    })
    .grow(1.0);
    let muted = track.is_muted();
    let solo = track.is_solo();
    let mute = choice(tr!("animator.sound.mute_short"), muted)
        .on_press(reach.act(move |editing| {
            editing.edit_sound(SoundEdit::Mute {
                track: id,
                muted: !muted,
            });
        }))
        .tooltip(tr!("animator.sound.mute"));
    let solo_button = choice(tr!("animator.sound.solo_short"), solo)
        .on_press(reach.act(move |editing| {
            editing.edit_sound(SoundEdit::Solo {
                track: id,
                solo: !solo,
            });
        }))
        .tooltip(tr!("animator.sound.solo"));
    let range = SoundSetting::Volume.range();
    let fader = slider(shown.volume.clamp(*range.start(), *range.end()))
        .range(range)
        .control_size(ControlSize::Small)
        .on_change(reach.act_with(move |editing, value: f32| {
            editing.draft_sound_levels(id, &[(SoundSetting::Volume, value)]);
        }))
        .on_commit(reach.act_with(move |editing, value: f32| {
            editing.apply_sound_levels(id, &[(SoundSetting::Volume, value)]);
        }))
        .tooltip(tr!("animator.sound.volume"))
        .fill_width();
    let spatial = track.placement().is_spatial();
    let mode = tool_button(
        match spatial {
            true => MaterialSymbol::EXPLORE,
            false => MaterialSymbol::GRAPHIC_EQ,
        },
        match spatial {
            true => tr!("animator.sound.to_stereo"),
            false => tr!("animator.sound.to_spatial"),
        },
    )
    .on_press(reach.act(move |editing| set_mode(editing, id, !spatial)));
    let decibels = wording::decibels(shown.volume);
    let middle = column! {
        row! {
            name;
            mute;
            solo_button;
        }
        .gap(Space::NONE)
        .align_items(Align::Center)
        .height(ROW);
        fader;
        row! {
            mode;
            text(decibels)
                .caption()
                .muted()
                .no_wrap()
                .odometer(Counting::Value(f64::from(shown.volume)));
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .height(ROW);
    }
    .gap(Space::NONE)
    .grow(1.0);
    let attenuation = *track.placement().attenuation();
    let pad = match spatial {
        true => Pad::radar(
            shown.x,
            shown.z,
            attenuation,
            reach.act_with(move |editing, levels: Levels| editing.draft_sound_levels(id, &levels)),
            reach.act_with(move |editing, levels: Levels| {
                editing.apply_sound_levels(id, &levels);
            }),
        ),
        false => Pad::fan(
            shown.pan,
            shown.distance,
            attenuation,
            reach.act_with(move |editing, levels: Levels| editing.draft_sound_levels(id, &levels)),
            reach.act_with(move |editing, levels: Levels| {
                editing.apply_sound_levels(id, &levels);
            }),
        ),
    };
    let tint = tint(index);
    row! {
        container(spacer()).width(STRIPE).fill_height().background(tint);
        Element::new(Handle::new(id, index, count, board, reach)).width(14.0).fill_height();
        middle;
        Element::new(pad).width(PAD).height(PAD);
        Element::new(Meter::new(transport, id)).width(METER).height(PAD);
    }
    .gap(Space::TIGHT)
    .align_items(Align::Center)
    .padding(Inset::exact(0.0, INSET, 0.0, 0.0))
    .width(NAMES_WIDTH)
    .height(TRACK_HEIGHT)
    .background(background)
}

fn following() -> Motion {
    match motion::DRAG {
        Curve::Spring(spring) => Motion::CustomSpring(spring),
        Curve::Tween { .. } => Motion::Standard,
    }
}

fn finish_renaming(editing: &mut (dyn SoundEditing + 'static)) {
    let Some((track, name)) = editing.sound_board().finish_renaming() else {
        return;
    };
    let name = name.trim();
    if name.is_empty() {
        return;
    }
    editing.edit_sound(SoundEdit::RenameTrack {
        track,
        name: name.to_owned(),
    });
}
