use std::time::Duration;

use rikka_mpris::Command;

use crate::clip::Clip;

/// What a service plays, as the desktop's media controls see it.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum NowPlaying {
    #[default]
    Nothing,
    /// Something is starting whose title is not known yet; the controls keep what they show.
    Arriving,
    Clip(Box<Clip>),
}

impl From<Clip> for NowPlaying {
    fn from(clip: Clip) -> NowPlaying {
        NowPlaying::Clip(Box::new(clip))
    }
}

/// One step a service takes for the desktop's media controls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order {
    Toggle,
    /// Pause and, unless it is live, go back to the start.
    Stop,
    SeekTo(Duration),
    SetVolume(f32),
    Next,
    Previous,
}

impl NowPlaying {
    /// The order that carries out `command` on what plays now, if it changes anything.
    #[must_use]
    pub fn order(&self, command: &Command) -> Option<Order> {
        match (self, command) {
            (NowPlaying::Clip(clip), command) => clip.order(command),
            (NowPlaying::Arriving, Command::Next) => Some(Order::Next),
            (NowPlaying::Arriving, Command::Previous) => Some(Order::Previous),
            (NowPlaying::Arriving | NowPlaying::Nothing, _) => None,
        }
    }
}
