use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::time::Instant;

use animator_sound::Poses;
use animator_stage::Replica;
use animator_transport::MixLayout;
use rikka_audio_decode::WavWriter;
use rikka_types::PixelSize;
use rikka_video::{AudioConfig, AudioEncoder, SoundFormat};

use super::encode::PROGRESS_EVERY;
use super::mixdown::Mixdown;
use super::plan::Plan;
use super::render::{KILO, open_recorder};
use super::{ExportError, Report, Reporter, Request, Summary};
use crate::encoding::Encoding;
use crate::{MIX_CHANNELS, MIX_RATE};

const POSING_SIZE: u32 = 16;

enum AudioSink {
    Wav(WavWriter),
    Aac(AudioEncoder),
}

impl AudioSink {
    fn open(encoding: &Encoding, path: &Path) -> Result<AudioSink, ExportError> {
        Ok(match encoding.sound_format {
            SoundFormat::Wav => AudioSink::Wav(WavWriter::create(
                path,
                MIX_RATE,
                MIX_CHANNELS,
                encoding.wav_depth,
            )?),
            SoundFormat::Aac => AudioSink::Aac(AudioEncoder::new(
                path,
                AudioConfig::new(MIX_RATE, MIX_CHANNELS)
                    .bitrate(u64::from(encoding.sound_bitrate) * KILO),
            )?),
        })
    }

    fn write(&mut self, samples: &[f32]) -> Result<(), ExportError> {
        match self {
            AudioSink::Wav(writer) => writer.write(samples)?,
            AudioSink::Aac(encoder) => encoder.push(samples)?,
        }
        Ok(())
    }

    fn finish(self) -> Result<(), ExportError> {
        match self {
            AudioSink::Wav(writer) => writer.finish()?,
            AudioSink::Aac(encoder) => {
                encoder.finish()?;
            }
        }
        Ok(())
    }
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
    let mut sink = AudioSink::open(&export.encoding, &path)?;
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
