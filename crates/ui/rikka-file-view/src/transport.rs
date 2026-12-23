use std::time::Duration;

use rikka_format::format_duration;
use rikka_ui::{
    Align, Counting, Length, MaterialSymbol, Space, Styled, Text, TextStyled, View, motion, text,
};
use rikka_widgets::{button, icon, row, seek_bar, slider};

use crate::player::Player;
use crate::view::FileView;

const VOLUME_WIDTH: f32 = 88.0;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Playback {
    playing: bool,
    position: Duration,
    duration: Option<Duration>,
    volume: Option<f32>,
    dead: bool,
}

impl Playback {
    pub(crate) fn of(player: &dyn Player) -> Self {
        Self {
            playing: player.is_playing(),
            position: player.position(),
            duration: player.duration(),
            volume: player.volume(),
            dead: player.is_dead(),
        }
    }
}

pub(crate) fn transport(playback: Playback) -> impl View {
    let glyph = if playback.playing {
        MaterialSymbol::PAUSE
    } else {
        MaterialSymbol::PLAY_ARROW
    };

    let total = playback
        .duration
        .map_or_else(|| String::from("--:--"), format_duration);

    row! {
        button(icon(glyph).extent(Length::px(20.0)))
        .icon_only()
        .enabled(!playback.dead)
        .on_press(|view: &mut FileView| view.play_pause());
        clock(format_duration(playback.position));
        seek_bar(playback.position, playback.duration.unwrap_or_default())
            .on_seek(|view: &mut FileView, position: Duration| view.seek(position))
            .on_scrub(|view: &mut FileView, position: Duration| view.seek(position))
            .grow(1.0);
        clock(total).odometer(Counting::Value(
            playback.duration.unwrap_or_default().as_secs_f64(),
        ));
        if let Some(volume) = playback.volume {
            motion::advance(
                "volume",
                row! {
                    icon(MaterialSymbol::VOLUME_UP).extent(Length::px(18.0));
                    slider(volume)
                        .range(0.0..=1.0)
                        .on_change(|view: &mut FileView, volume| view.set_volume(volume))
                        .width(VOLUME_WIDTH);
                }
                .gap(Space::NORMAL)
                .align_items(Align::Center),
            );
        }
    }
    .gap(Space::NORMAL)
    .align_items(Align::Center)
    .fill_width()
}

fn clock(reading: String) -> Text {
    text(reading).caption().muted().no_wrap()
}
