use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

use animator_sound::Poses;
use rikka_renderer::Readback;
use rikka_types::PixelSize;
use rikka_video::{EncodedVideo, VideoEncoder};

use super::mixdown::Mixdown;
use super::plan::Plan;
use super::preview::preview;
use super::{ExportError, Report, Reporter};
use crate::MIX_RATE;

pub(crate) const PROGRESS_EVERY: Duration = Duration::from_millis(100);
const PREVIEW_EVERY: Duration = Duration::from_millis(400);

pub(crate) struct Shot {
    pub(crate) readback: Readback,
    pub(crate) poses: Poses,
}

pub(crate) struct Encoder {
    pub(crate) encoder: VideoEncoder,
    pub(crate) plan: Plan,
    pub(crate) mixdown: Option<Mixdown>,
    pub(crate) size: PixelSize,
    pub(crate) report: Reporter,
    pub(crate) cancel: Arc<AtomicBool>,
}

impl Encoder {
    pub(crate) fn run(
        mut self,
        shots: &Receiver<Shot>,
        returned: &Sender<Readback>,
    ) -> Result<Option<EncodedVideo>, ExportError> {
        let total = self.plan.frames();
        let PixelSize { width, height } = self.size;
        let mut pushed = 0;
        let mut reported_at: Option<Instant> = None;
        let mut last_preview: Option<Instant> = None;
        for Shot { readback, poses } in shots {
            if self.cancel.load(Ordering::Relaxed) {
                return Ok(None);
            }
            if let Some(mixdown) = &mut self.mixdown {
                mixdown.hear(poses);
                if pushed > 0 {
                    let mixed = mixdown.mix(self.plan.samples(pushed - 1, MIX_RATE));
                    self.encoder.push_audio(mixed)?;
                }
            }
            self.encoder.push_frame(readback.pixels())?;
            pushed += 1;
            let last = pushed == total;
            if last || reported_at.is_none_or(|reported_at| reported_at.elapsed() >= PROGRESS_EVERY)
            {
                reported_at = Some(Instant::now());
                (self.report)(Report::Advanced { frames: pushed });
            }
            if last || last_preview.is_none_or(|at| at.elapsed() >= PREVIEW_EVERY) {
                last_preview = Some(Instant::now());
                (self.report)(Report::Previewed(preview(readback.pixels(), width, height)));
            }
            let _ = returned.send(readback);
        }
        if self.cancel.load(Ordering::Relaxed) || pushed < total {
            return Ok(None);
        }
        if let Some(mixdown) = &mut self.mixdown {
            let mixed = mixdown.mix(self.plan.samples(pushed - 1, MIX_RATE));
            self.encoder.push_audio(mixed)?;
        }
        (self.report)(Report::Finishing);
        Ok(Some(self.encoder.finish()?))
    }
}
