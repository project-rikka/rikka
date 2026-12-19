use std::sync::Arc;
use std::time::{Duration, Instant};

use rikka_audio::{AudioCapture, CaptureConfig, CaptureSource};
use rikka_sync::Mutex;

use crate::error::{Error, Result};

pub(crate) const NAME: &str = "rikka-spectrum";

const CHANNELS: u16 = 2;
const STALE: Duration = Duration::from_millis(250);
const KEPT: usize = 16_384;
const DRAINED: usize = 4_096;

pub type Frame = [f32; 2];

#[derive(Clone)]
pub struct Tap(Arc<Listening>);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cursor(u64);

struct Listening {
    capture: AudioCapture,
    channels: usize,
    kept: Mutex<Kept>,
}

struct Kept {
    frames: Vec<Frame>,
    written: u64,
    drained: Vec<f32>,
    last: Option<Instant>,
}

impl Tap {
    pub fn listen() -> Result<Tap> {
        let capture = AudioCapture::start(
            CaptureConfig::default()
                .source(CaptureSource::SystemAudio)
                .channels(CHANNELS)
                .node_name(NAME)
                .passive()
                .buffered(STALE),
        )
        .map_err(|error| Error::Unreachable(error.to_string()))?;
        let channels = usize::from(capture.channels()).max(1);
        let kept = Kept {
            frames: vec![[0.0; 2]; KEPT],
            written: 0,
            drained: vec![0.0; DRAINED - DRAINED % channels],
            last: None,
        };
        Ok(Tap(Arc::new(Listening {
            capture,
            channels,
            kept: Mutex::new(kept),
        })))
    }

    #[must_use]
    pub fn sample_rate(&self) -> u32 {
        self.0.capture.sample_rate()
    }

    pub fn take(&self, cursor: &mut Cursor, into: &mut Vec<Frame>) -> bool {
        let mut kept = self.0.kept.lock();
        kept.drain(&self.0.capture, self.0.channels);
        let written = kept.written;
        let behind = match cursor.0 <= written {
            true => written - cursor.0,
            false => written,
        };
        let from = written - behind.min(KEPT as u64);
        into.extend((from..written).map(|position| kept.frames[(position % KEPT as u64) as usize]));
        cursor.0 = written;
        kept.last.is_some_and(|last| last.elapsed() < STALE)
    }

    #[must_use]
    pub fn is(&self, other: &Tap) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Kept {
    fn drain(&mut self, capture: &AudioCapture, channels: usize) {
        loop {
            let taken = capture.read(&mut self.drained);
            if taken == 0 {
                return;
            }
            self.last = Some(Instant::now());
            for at in (0..taken).step_by(channels) {
                let left = self.drained[at];
                let right = match channels {
                    1 => left,
                    _ => self.drained[at + 1],
                };
                self.frames[(self.written % KEPT as u64) as usize] = [left, right];
                self.written += 1;
            }
        }
    }
}

impl std::fmt::Debug for Tap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tap")
            .field("sample_rate", &self.sample_rate())
            .finish_non_exhaustive()
    }
}
