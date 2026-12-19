use rikka_app::prelude::*;

use crate::nav::Place;
use crate::tube::Tube;

const SHORT_SKIP: f32 = 5.0;
const LONG_SKIP: f32 = 10.0;

fn watching(tube: &Tube) -> bool {
    tube.player.is_some()
}

fn on_shorts(tube: &Tube) -> bool {
    tube.here().nav.current() == &Place::Shorts
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shortcut {
    Play,
    Next,
    Mute,
    Captions,
    Theater,
    Fullscreen,
}

impl Shortcut {
    const ALL: [Shortcut; 6] = [
        Shortcut::Play,
        Shortcut::Next,
        Shortcut::Mute,
        Shortcut::Captions,
        Shortcut::Theater,
        Shortcut::Fullscreen,
    ];

    fn keys(self) -> (Key, Modifiers) {
        match self {
            Shortcut::Play => (Key::Char('k'), Modifiers::NONE),
            Shortcut::Next => (Key::Char('n'), Modifiers::SHIFT),
            Shortcut::Mute => (Key::Char('m'), Modifiers::NONE),
            Shortcut::Captions => (Key::Char('c'), Modifiers::NONE),
            Shortcut::Theater => (Key::Char('t'), Modifiers::NONE),
            Shortcut::Fullscreen => (Key::Char('f'), Modifiers::NONE),
        }
    }

    pub(crate) fn chord(self) -> rikka_input::Chord {
        let (key, modifiers) = self.keys();
        rikka_input::Chord::new(modifiers, key)
    }

    fn act(self, tube: &mut Tube) {
        match self {
            Shortcut::Play => tube.key_play(),
            Shortcut::Next => tube.key_with_player(Tube::play_next),
            Shortcut::Mute => tube.key_with_player(Tube::toggle_mute),
            Shortcut::Captions => tube.key_with_player(Tube::toggle_captions),
            Shortcut::Theater => tube.key_with_player(Tube::toggle_theater),
            Shortcut::Fullscreen => tube.key_with_player(Tube::toggle_fullscreen),
        }
    }
}

pub(crate) fn bind(frame: Container) -> Container {
    let frame = Shortcut::ALL.into_iter().fold(frame, |frame, shortcut| {
        let (key, modifiers) = shortcut.keys();
        frame.on_chord(key, modifiers, move |tube: &mut Tube| shortcut.act(tube))
    });
    frame
        .on_chord(Key::Char(' '), Modifiers::NONE, |tube: &mut Tube| {
            tube.key_play()
        })
        .on_chord(Key::Char('j'), Modifiers::NONE, |tube: &mut Tube| {
            tube.key_skip(-LONG_SKIP)
        })
        .on_chord(Key::Char('l'), Modifiers::NONE, |tube: &mut Tube| {
            tube.key_skip(LONG_SKIP)
        })
        .on_chord(Key::ArrowLeft, Modifiers::NONE, |tube: &mut Tube| {
            tube.key_skip(-SHORT_SKIP)
        })
        .on_chord(Key::ArrowRight, Modifiers::NONE, |tube: &mut Tube| {
            tube.key_skip(SHORT_SKIP)
        })
        .on_chord(Key::ArrowUp, Modifiers::NONE, |tube: &mut Tube| {
            tube.key_up_down(true)
        })
        .on_chord(Key::ArrowDown, Modifiers::NONE, |tube: &mut Tube| {
            tube.key_up_down(false)
        })
        .on_chord(Key::Escape, Modifiers::NONE, |tube: &mut Tube| {
            tube.leave_fullscreen()
        })
        .on_command(Command::Back, |tube: &mut Tube| tube.back())
        .on_command(Command::Forward, |tube: &mut Tube| tube.forward())
        .on_command(Command::Find, |tube: &mut Tube| tube.focus_search())
}

impl Tube {
    fn key_play(&mut self) {
        match watching(self) {
            true => self.toggle_play(),
            false => skip_view(),
        }
    }

    fn key_skip(&mut self, seconds: f32) {
        match watching(self) && !on_shorts(self) {
            true => self.skip_by(seconds),
            false => skip_view(),
        }
    }

    fn key_up_down(&mut self, up: bool) {
        if on_shorts(self) {
            self.step_short(!up);
            return;
        }
        match watching(self) {
            true => self.nudge_volume(up),
            false => skip_view(),
        }
    }

    fn key_with_player(&mut self, action: fn(&mut Tube)) {
        match watching(self) {
            true => action(self),
            false => skip_view(),
        }
    }

    fn focus_search(&mut self) {
        self.here_mut().search.field.select_all();
        self.here_mut().search.focused = true;
    }
}
