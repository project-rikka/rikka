use std::time::Duration;

use rikka_audio::{
    AudioEngine, EngineConfig, PlayParams, PlaybackEvent, PlaybackHandle, PlaybackWatch,
};
use rikka_types::{Locator, MediaClock};

use crate::error::Error;

pub(crate) struct Voice {
    handle: PlaybackHandle,
    clock: Option<MediaClock>,
    _watch: PlaybackWatch,
    _engine: AudioEngine,
}

impl Voice {
    pub(crate) fn open(
        sound: Locator,
        heard: impl Fn(PlaybackEvent) + Send + Sync + 'static,
    ) -> Result<Voice, Error> {
        let engine = AudioEngine::new(EngineConfig::new())?;
        let handle = engine.stream_with(sound, PlayParams::new().start_paused())?;
        let clock = handle.clock();
        let watch = handle.watch(heard);
        Ok(Voice {
            handle,
            clock,
            _watch: watch,
            _engine: engine,
        })
    }

    pub(crate) fn play(&self) {
        if self.handle.is_paused() {
            self.handle.resume();
        }
    }

    pub(crate) fn pause(&self) {
        if !self.handle.is_paused() {
            self.handle.pause();
        }
    }

    pub(crate) fn seek(&self, at: Duration) {
        self.handle.seek(at);
    }

    pub(crate) fn set_volume(&self, volume: f32) {
        self.handle.set_volume(volume);
    }

    pub(crate) fn set_looping(&self, looping: bool) {
        self.handle.set_looping(looping);
    }

    pub(crate) fn is_finished(&self) -> bool {
        self.handle.is_finished()
    }

    pub(crate) fn is_buffered(&self) -> bool {
        self.handle.is_buffered()
    }

    pub(crate) fn clock(&self) -> Option<MediaClock> {
        self.clock.clone()
    }

    pub(crate) fn position(&self) -> Duration {
        match &self.clock {
            Some(clock) => clock.read().position,
            None => self.handle.position(),
        }
    }

    pub(crate) fn duration(&self) -> Option<Duration> {
        self.handle.duration()
    }
}

impl Drop for Voice {
    fn drop(&mut self) {
        self.handle.stop();
    }
}

impl std::fmt::Debug for Voice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Voice")
            .field("handle", &self.handle)
            .finish_non_exhaustive()
    }
}
