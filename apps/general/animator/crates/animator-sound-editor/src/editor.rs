use std::sync::Arc;

use animator_sound::{Rendering, SoundEdit};
use animator_timeline::{NAMES_WIDTH, RULER_HEIGHT, SCROLLBAR_SIZE, playhead};
use rikka_app::prelude::*;
use rikka_widgets::row;

use crate::editing::Desk;
use crate::header::headers;
use crate::lanes::Lanes;

pub fn sound_editor(desk: Desk<'_>) -> impl View {
    let lanes = Lanes::new(
        Arc::clone(desk.sound()),
        desk.chosen_track(),
        desk.timeline(),
        desk.transport(),
        desk.sound_board(),
        desk.can_paste_sound_clips(),
        desk.reach(),
    );
    let names = container(container(headers(desk)).clipped().fill())
        .padding(Inset::exact(RULER_HEIGHT, 0.0, SCROLLBAR_SIZE, 0.0))
        .width(NAMES_WIDTH)
        .fill_height()
        .position(0.0, 0.0);
    column_of([
        Element::new(lanes).grow(1.0).fill_width(),
        names.build(),
        corner(desk).build().position(0.0, 0.0),
        playhead(desk.timeline(), desk.transport())
            .build()
            .position(0.0, 0.0)
            .fill(),
    ])
    .fill()
}

fn corner(desk: Desk<'_>) -> impl View {
    let headphones = desk.sound().rendering() == Rendering::Headphones;
    let snaps = desk.sound_board().snaps();
    let rendering = tool_button(
        match headphones {
            true => MaterialSymbol::HEADPHONES,
            false => MaterialSymbol::SPEAKER,
        },
        match headphones {
            true => tr!("animator.sound.rendering.headphones"),
            false => tr!("animator.sound.rendering.speakers"),
        },
    )
    .on_press(desk.act(move |editing| {
        let rendering = match headphones {
            true => Rendering::Speakers,
            false => Rendering::Headphones,
        };
        editing.edit_sound(SoundEdit::Render(rendering));
    }));
    let board = desk.sound_board().clone();
    row! {
        tool_button(MaterialSymbol::ADD, tr!("animator.sound.add_track"))
            .on_press(desk.act(|editing| editing.add_sound_track()));
        tool_button(MaterialSymbol::ALIGN_HORIZONTAL_CENTER, tr!("animator.sound.snapping"))
            .checked(snaps)
            .on_press(move || board.toggle_snapping());
        spacer().grow(1.0);
        rendering;
    }
    .gap(Space::NONE)
    .align_items(Align::Center)
    .padding(Inset::xy(Space::TIGHT, Space::NONE))
    .width(NAMES_WIDTH)
    .height(RULER_HEIGHT)
    .background(palette().surface_variant)
}
