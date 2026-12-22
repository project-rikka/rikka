use std::time::Duration;

use rikka_mpris::{Abilities, Command, Playback, Status, Track};

use crate::now_playing::Order;

/// A video or sound a service has loaded or is about to start.
#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    /// What is playing; a live stream has no `length`.
    pub track: Track,
    /// Whether it plays, or starts by itself once it is `ready`.
    pub playing: bool,
    /// Whether it can be paused, resumed and sought.
    pub ready: bool,
    pub position: Duration,
    pub volume: f32,
    pub next: bool,
    pub previous: bool,
}

impl Clip {
    #[must_use]
    pub fn playback(self) -> Playback {
        Playback {
            status: match self.playing {
                true => Status::Playing,
                false => Status::Paused,
            },
            abilities: Abilities {
                play: self.ready,
                pause: self.ready,
                next: self.next,
                previous: self.previous,
                seek: self.seekable_length().is_some(),
                control: true,
            },
            position: self.position,
            volume: f64::from(self.volume),
            track: Some(self.track),
            ..Playback::default()
        }
    }

    fn seekable_length(&self) -> Option<Duration> {
        self.track
            .length
            .filter(|length| self.ready && !length.is_zero())
    }

    pub(crate) fn order(&self, command: &Command) -> Option<Order> {
        match command {
            Command::Play => (self.ready && !self.playing).then_some(Order::Toggle),
            Command::Pause => (self.ready && self.playing).then_some(Order::Toggle),
            Command::PlayPause => self.ready.then_some(Order::Toggle),
            Command::Stop => self.ready.then_some(Order::Stop),
            Command::SeekBy { forward, by } => self.sought_by(*forward, *by),
            Command::SeekTo(at) => self
                .seekable_length()
                .map(|length| Order::SeekTo((*at).min(length))),
            Command::Volume(volume) => Some(Order::SetVolume(volume.clamp(0.0, 1.0) as f32)),
            Command::Next => Some(Order::Next),
            Command::Previous => Some(Order::Previous),
            Command::Shuffle(_) | Command::Repeat(_) | Command::Raise | Command::Quit => None,
        }
    }

    fn sought_by(&self, forward: bool, by: Duration) -> Option<Order> {
        let length = self.seekable_length()?;
        Some(match forward {
            false => Order::SeekTo(self.position.saturating_sub(by)),
            true => match self.position.saturating_add(by) {
                at if at > length && self.next => Order::Next,
                at => Order::SeekTo(at.min(length)),
            },
        })
    }
}
