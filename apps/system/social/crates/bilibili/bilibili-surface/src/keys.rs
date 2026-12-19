use rikka_app::prelude::*;

use crate::hub::Bili;
use crate::nav::Route;

const SKIP: f32 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shortcut {
    Play,
    Mute,
    Danmaku,
    Fullscreen,
}

impl Shortcut {
    const ALL: [Shortcut; 4] = [
        Shortcut::Play,
        Shortcut::Mute,
        Shortcut::Danmaku,
        Shortcut::Fullscreen,
    ];

    fn keys(self) -> (Key, Modifiers) {
        match self {
            Shortcut::Play => (Key::Char(' '), Modifiers::NONE),
            Shortcut::Mute => (Key::Char('m'), Modifiers::NONE),
            Shortcut::Danmaku => (Key::Char('d'), Modifiers::NONE),
            Shortcut::Fullscreen => (Key::Char('f'), Modifiers::NONE),
        }
    }

    pub(crate) fn chord(self) -> rikka_input::Chord {
        let (key, modifiers) = self.keys();
        rikka_input::Chord::new(modifiers, key)
    }

    fn act(self, bili: &mut Bili) {
        match self {
            Shortcut::Play => bili.with_player(Bili::toggle_play),
            Shortcut::Mute => bili.with_player(Bili::toggle_mute),
            Shortcut::Danmaku => bili.with_player(Bili::toggle_danmaku),
            Shortcut::Fullscreen => bili.with_player(Bili::toggle_fullscreen),
        }
    }
}

pub(crate) fn bind(frame: Container) -> Container {
    Shortcut::ALL
        .into_iter()
        .fold(frame, |frame, shortcut| {
            let (key, modifiers) = shortcut.keys();
            frame.on_chord(key, modifiers, move |bili: &mut Bili| shortcut.act(bili))
        })
        .on_chord(Key::ArrowLeft, Modifiers::NONE, |bili: &mut Bili| {
            bili.with_player(|bili| bili.skip_by(-SKIP))
        })
        .on_chord(Key::ArrowRight, Modifiers::NONE, |bili: &mut Bili| {
            bili.with_player(|bili| bili.skip_by(SKIP))
        })
        .on_chord(Key::ArrowUp, Modifiers::NONE, |bili: &mut Bili| {
            bili.with_player(|bili| bili.nudge_volume(true))
        })
        .on_chord(Key::ArrowDown, Modifiers::NONE, |bili: &mut Bili| {
            bili.with_player(|bili| bili.nudge_volume(false))
        })
        .on_chord(Key::Escape, Modifiers::NONE, Bili::escape)
        .on_chord(Key::ArrowLeft, Modifiers::ALT, Bili::back)
        .on_chord(Key::F(5), Modifiers::NONE, Bili::refresh_top)
        .on_chord(Key::Char('r'), Modifiers::CONTROL, Bili::refresh_top)
        .on_command(Command::Back, Bili::back)
}

impl Bili {
    fn with_player(&mut self, action: fn(&mut Bili)) {
        let watching = matches!(self.here().nav.top(), Route::Video { .. } | Route::Room(_))
            && self.player.is_some();
        match watching {
            true => action(self),
            false => skip_view(),
        }
    }

    fn escape(&mut self) {
        if self.is_fullscreen() {
            self.leave_fullscreen();
        } else if self.here().coining.is_some() {
            self.close_coining();
        } else if self.here().filing.is_some() {
            self.close_filing();
        } else if self.here().suggestions.is_some() {
            self.close_suggestions();
        } else {
            self.back();
        }
    }
}
