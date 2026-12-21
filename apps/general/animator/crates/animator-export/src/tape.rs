use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::time::Instant;

use animator_sound::Poses;
use animator_stage::Replica;
use animator_transport::MixLayout;
use rikka_types::PixelSize;
use rikka_video::{AudioConfig, AudioSink};

use super::encode::PROGRESS_EVERY;
use super::mixdown::Mixdown;
use super::plan::Plan;
use super::render::{KILO, open_recorder};
use super::{ExportError, Report, Reporter, Request, Summary};
use crate::encoding::Encoding;
use crate::{MIX_CHANNELS, MIX_RATE};

const POSING_SIZE: u32 = 16;

fn open_sink(encoding: &Encoding, path: &Path) -> Result<AudioSink, ExportError> {
    let config =
        AudioConfig::new(MIX_RATE, MIX_CHANNELS).bitrate(u64::from(encoding.sound_bitrate) * KILO);
    Ok(AudioSink::create(
        path,
        encoding.sound_format,
        config,
        encoding.wav_depth,
    )?)
}

pub(crate) fn tape(
    request: Request,
    staged: &Receiver<Replica>,
    report: &Reporter,
    cancel: &AtomicBool,
) -> Result<Option<Summary>, ExportError> {
    let Request {
        export,
        sound,
        path,
    } = request;
    let Some(sound) = sound.filter(|sound| !sound.arrangement.is_empty()) else {
        return Err(ExportError::Silent);
    };
    let anchors = sound.anchors();
    let mut recorder = match sound.needs_stage() {
        true => match open_recorder(staged, PixelSize::new(POSING_SIZE, POSING_SIZE), cancel)? {
            Some(recorder) => Some(recorder),
            None => return Ok(None),
        },
        false => None,
    };
    let mut mixdown = Mixdown::open(&sound, MixLayout::Stereo);
    if cancel.load(Ordering::Relaxed) {
        return Ok(None);
    }
    let plan = Plan::for_export(&export);
    let mut sink = open_sink(&export.encoding, &path)?;
    report(Report::Opened { backend: None });
    let total = plan.frames();
    let mut reported_at: Option<Instant> = None;
    for index in 0..total {
        if cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let time = plan.time(index);
        mixdown.hear(match &mut recorder {
            Some(recorder) => recorder.poses(time, &anchors),
            None => Poses::default(),
        });
        if index > 0 {
            sink.write(mixdown.mix(plan.samples(index - 1, MIX_RATE)))?;
        }
        if reported_at.is_none_or(|at| at.elapsed() >= PROGRESS_EVERY) {
            reported_at = Some(Instant::now());
            report(Report::Advanced { frames: index });
        }
    }
    sink.write(mixdown.mix(plan.samples(total - 1, MIX_RATE)))?;
    report(Report::Advanced { frames: total });
    report(Report::Finishing);
    sink.finish()?;
    Ok(Some(Summary {
        path,
        frames: total,
        duration: plan.duration(),
        sound: true,
        backend: None,
        undecodable: mixdown.undecodable(),
    }))
}
