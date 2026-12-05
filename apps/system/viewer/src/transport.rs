use std::time::Duration;

use rikka_app::prelude::*;
use rikka_format::format_duration;

use crate::screen::Screen;

const VOLUME_WIDTH: f32 = 88.0;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Playback {
    pub(crate) playing: bool,
    pub(crate) position: Duration,
    pub(crate) duration: Option<Duration>,
    pub(crate) volume: Option<f32>,
    pub(crate) dead: bool,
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
        .on_press(|screen: &mut Screen| screen.play_pause());
        readout(format_duration(playback.position));
        seek_bar(playback.position, playback.duration.unwrap_or_default())
            .on_seek(|screen: &mut Screen, position: Duration| screen.seek(position))
            .on_scrub(|screen: &mut Screen, position: Duration| screen.seek(position))
            .grow(1.0);
        readout(total).odometer(Counting::Value(
            playback.duration.unwrap_or_default().as_secs_f64(),
        ));
        if let Some(volume) = playback.volume {
            motion::advance(
                "volume",
                row! {
                    icon(MaterialSymbol::VOLUME_UP).extent(Length::px(18.0));
                    slider(volume)
                        .range(0.0..=1.0)
                        .on_change(|screen: &mut Screen, volume| screen.set_volume(volume))
                        .width(VOLUME_WIDTH);
                }
                .gap(Space::NORMAL)
                .align_items(Align::Center),
            );
        }
    }
    .gap(Space::NORMAL)
    .align_items(Align::Center)
}

fn readout(clock: String) -> Text {
    text(clock).caption().muted().no_wrap()
}
