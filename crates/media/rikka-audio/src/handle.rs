use std::sync::{Arc, Weak};
use std::time::Duration;

use rikka_audio_mix::{PlaybackEvent, PlaybackWatch, StreamShared, VoiceShared};

use crate::suspend::OutputWaker;
use crate::watch::Watched;

#[derive(Debug, Clone)]
pub struct PlaybackHandle {
    pub(crate) shared: Arc<VoiceShared>,
    pub(crate) stream: Option<Arc<StreamShared>>,
    pub(crate) fed: bool,
    pub(crate) source_rate: u32,
    pub(crate) duration: Option<Duration>,
    pub(crate) waker: OutputWaker,
    pub(crate) watched: Weak<Watched>,
}

impl PlaybackHandle {
    pub fn set_volume(&self, volume: f32) {
        self.shared.set_volume(volume);
    }

    pub fn volume(&self) -> f32 {
        self.shared.volume()
    }

    pub fn speed(&self) -> f32 {
        self.shared.speed()
    }

    pub fn set_pan(&self, pan: f32) {
        self.shared.set_pan(pan);
    }

    pub fn pan(&self) -> f32 {
        self.shared.pan()
    }

    pub fn set_looping(&self, looping: bool) {
        self.shared.set_looping(looping);
        self.notify_producer();
    }

    pub fn pause(&self) {
        self.shared.set_paused(true);
        self.notify_producer();
    }

    pub fn resume(&self) {
        self.shared.set_paused(false);
        self.notify_producer();
        self.waker.wake();
    }

    pub fn is_paused(&self) -> bool {
        self.shared.is_paused()
    }

    pub fn stop(&self) {
        self.shared.stop();
        self.notify_producer();
        self.waker.wake();
    }

    pub fn watch(&self, listener: impl Fn(PlaybackEvent) + Send + Sync + 'static) -> PlaybackWatch {
        let listener: Arc<dyn Fn(PlaybackEvent) + Send + Sync> = Arc::new(listener);
        let listeners = self.shared.listeners();
        let watch = listeners.add(Arc::clone(&listener));
        if let Some(watched) = self.watched.upgrade() {
            watched.add(self.clone());
        }
        if listeners.has_finished() {
            listener(PlaybackEvent::Finished);
        }
        watch
    }

    pub fn is_finished(&self) -> bool {
        self.shared.is_finished()
    }

    pub fn seek(&self, position: Duration) {
        match &self.stream {
            Some(stream) if self.fed => stream.request_flush(),
            Some(stream) => stream.request_seek(position.as_secs_f64()),
            None => self.shared.seek_to(position, self.source_rate),
        }
        self.waker.wake();
    }

    pub fn flush(&self) {
        match &self.stream {
            Some(stream) if self.fed => stream.request_flush(),
            Some(stream) => stream.request_seek(stream.position().as_secs_f64()),
            None => {}
        }
        self.waker.wake();
    }

    pub fn position(&self) -> Duration {
        match &self.stream {
            Some(stream) => stream.position(),
            None => self.shared.position(self.source_rate),
        }
    }

    pub fn duration(&self) -> Option<Duration> {
        self.duration
    }

    pub fn underruns(&self) -> u32 {
        self.stream.as_ref().map_or(0, |stream| stream.underruns())
    }

    fn notify_producer(&self) {
        if let Some(stream) = &self.stream {
            stream.notify_producer();
        }
    }
}
