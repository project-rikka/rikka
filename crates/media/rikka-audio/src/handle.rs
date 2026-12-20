use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Weak};
use std::time::Duration;

use rikka_audio_mix::{PlaybackEvent, PlaybackWatch, StreamShared, VoiceShared};
use rikka_types::{ClockReading, ClockSource, MediaClock};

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
    pub(crate) latency: Arc<AtomicU64>,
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

    pub fn is_buffered(&self) -> bool {
        self.stream
            .as_ref()
            .is_none_or(|stream| stream.is_buffered())
    }

    pub fn is_starving(&self) -> bool {
        self.stream
            .as_ref()
            .is_some_and(|stream| stream.is_starving())
    }

    pub fn clock(&self) -> Option<MediaClock> {
        let stream = self.stream.as_ref()?;
        Some(MediaClock::new(AudibleClock {
            voice: Arc::clone(&self.shared),
            stream: Arc::clone(stream),
            latency: Arc::clone(&self.latency),
        }))
    }

    fn notify_producer(&self) {
        if let Some(stream) = &self.stream {
            stream.notify_producer();
        }
    }
}

struct AudibleClock {
    voice: Arc<VoiceShared>,
    stream: Arc<StreamShared>,
    latency: Arc<AtomicU64>,
}

impl ClockSource for AudibleClock {
    fn read(&self) -> ClockReading {
        let reading = self.stream.reading();
        let rate = f64::from(self.stream.output_rate());
        let speed = f64::from(self.voice.speed());
        let running = !self.voice.is_paused() && !self.voice.is_finished() && rate > 0.0;
        let elapsed = reading.stamp.elapsed().as_secs_f64() * rate * speed;
        let rendered = (reading.start as f64 + elapsed).min(reading.end as f64);
        let latency = self.latency.load(Ordering::Relaxed) as f64 * speed;
        let heard = match rate > 0.0 {
            true => (rendered - latency).max(0.0) / rate,
            false => 0.0,
        };
        ClockReading {
            position: reading.base + Duration::from_secs_f64(heard),
            lap: reading.lap,
            rate: if running { speed } else { 0.0 },
        }
    }
}
