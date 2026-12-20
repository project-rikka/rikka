use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, channel, sync_channel};

use animator_sound::{Poses, Source};
use animator_stage::{PanoramaRecorder, Recorder, Replica, StageError};
use animator_transport::MixLayout;
use rikka_renderer::{Readback, Renderer};
use rikka_types::PixelSize;
use rikka_video::{AudioConfig, EncoderConfig, VideoEncoder};

use super::encode::{Encoder, Pixels, Shot};
use super::mixdown::Mixdown;
use super::plan::Plan;
use super::tape::tape;
use super::{ExportError, Report, Reporter, Request, Summary};
use crate::encoding::Target;
use crate::export::{Export, sound_bitrate};
use crate::{MIX_CHANNELS, MIX_RATE};

pub(crate) const KILO: u64 = 1000;

enum Halt {
    Cancelled,
    Encoder,
    Failed(StageError),
}

trait Filming {
    type Picture: Pixels;

    const PICTURES: usize;

    const AHEAD: usize;

    fn renderer(&self) -> &Renderer;

    fn picture(&mut self) -> Self::Picture;

    fn shoot(
        &mut self,
        time: f32,
        anchors: &[Source],
        into: &mut Self::Picture,
    ) -> Result<Poses, StageError>;

    fn develop(&mut self, picture: &mut Self::Picture) -> Result<(), StageError>;
}

impl Filming for Recorder {
    type Picture = Readback;

    const PICTURES: usize = 4;

    const AHEAD: usize = 2;

    fn renderer(&self) -> &Renderer {
        Recorder::renderer(self)
    }

    fn picture(&mut self) -> Readback {
        self.readback()
    }

    fn shoot(
        &mut self,
        time: f32,
        anchors: &[Source],
        into: &mut Readback,
    ) -> Result<Poses, StageError> {
        self.render_frame(time, anchors, into)
    }

    fn develop(&mut self, picture: &mut Readback) -> Result<(), StageError> {
        self.read_back(picture)
    }
}

impl Filming for PanoramaRecorder {
    type Picture = Vec<u8>;

    const PICTURES: usize = 2;

    const AHEAD: usize = 0;

    fn renderer(&self) -> &Renderer {
        PanoramaRecorder::renderer(self)
    }

    fn picture(&mut self) -> Vec<u8> {
        Vec::new()
    }

    fn shoot(
        &mut self,
        time: f32,
        anchors: &[Source],
        into: &mut Vec<u8>,
    ) -> Result<Poses, StageError> {
        self.render_frame(time, anchors, into)
    }

    fn develop(&mut self, _: &mut Vec<u8>) -> Result<(), StageError> {
        Ok(())
    }
}

pub(crate) fn run(
    request: Request,
    staged: &Receiver<Replica>,
    report: &Reporter,
    cancel: &Arc<AtomicBool>,
) {
    let path = request.path.clone();
    let ended = match request.export.encoding.target {
        Target::Video => film(request, staged, report, cancel),
        Target::Audio => tape(request, staged, report, cancel),
    };
    let last = match ended {
        Ok(Some(summary)) => Report::Finished(summary),
        Ok(None) => {
            discard(&path);
            Report::Cancelled
        }
        Err(error) => {
            discard(&path);
            Report::Failed(error)
        }
    };
    report(last);
}

fn discard(path: &std::path::Path) {
    if let Err(error) = std::fs::remove_file(path)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(%error, path = %path.display(), "cannot remove partial export");
    }
}

pub(crate) fn open_recorder(
    staged: &Receiver<Replica>,
    size: PixelSize,
    cancel: &AtomicBool,
) -> Result<Option<Recorder>, ExportError> {
    open_stage(staged, cancel, |stage, renderer| {
        Recorder::open(stage, renderer, size)
    })
}

fn open_stage<F>(
    staged: &Receiver<Replica>,
    cancel: &AtomicBool,
    open: impl FnOnce(Replica, Renderer) -> Result<F, StageError>,
) -> Result<Option<F>, ExportError> {
    let renderer = Renderer::new(
        &rikka_gpu::Gpu::builder()
            .app_name("rikka-animator")
            .with_3d()
            .background_compute()
            .build()
            .map_err(ExportError::Renderer)?,
    )
    .map_err(ExportError::Renderer)?;
    let Ok(stage) = staged.recv() else {
        return Ok(None);
    };
    if cancel.load(Ordering::Relaxed) {
        return Ok(None);
    }
    let filming = open(stage, renderer)?;
    match cancel.load(Ordering::Relaxed) {
        true => Ok(None),
        false => Ok(Some(filming)),
    }
}

fn film(
    request: Request,
    staged: &Receiver<Replica>,
    report: &Reporter,
    cancel: &Arc<AtomicBool>,
) -> Result<Option<Summary>, ExportError> {
    let resolution = request.export.resolution;
    match request.export.sphere {
        None => {
            let size = PixelSize::new(resolution.width(), resolution.height());
            match open_recorder(staged, size, cancel)? {
                Some(recorder) => shoot(recorder, request, report, cancel),
                None => Ok(None),
            }
        }
        Some(sphere) => {
            let rig = sphere.rig(resolution.width());
            let opened = open_stage(staged, cancel, |stage, renderer| {
                PanoramaRecorder::open(stage, renderer, rig)
            })?;
            match opened {
                Some(recorder) => shoot(recorder, request, report, cancel),
                None => Ok(None),
            }
        }
    }
}

fn shoot<F: Filming>(
    mut filming: F,
    request: Request,
    report: &Reporter,
    cancel: &Arc<AtomicBool>,
) -> Result<Option<Summary>, ExportError> {
    let Request {
        export,
        sound,
        path,
    } = request;
    let size = PixelSize::new(export.resolution.width(), export.resolution.height());
    let plan = Plan::for_export(&export);
    let sound = sound.filter(|sound| export.encoding.sound && !sound.arrangement.is_empty());
    let anchors = sound
        .as_ref()
        .map(|sound| sound.anchors())
        .unwrap_or_default();
    let layout = export.mix_layout();
    let mixdown = sound.as_ref().map(|sound| Mixdown::open(sound, layout));
    let undecodable = mixdown.as_ref().map_or(0, Mixdown::undecodable);
    if cancel.load(Ordering::Relaxed) {
        return Ok(None);
    }
    let encoder = VideoEncoder::new(
        Some(filming.renderer().gpu()),
        &path,
        config(&export, mixdown.as_ref().map(|_| layout)),
    )?;
    let backend = encoder.backend();
    report(Report::Opened {
        backend: Some(backend),
    });

    let (shots, receiver) = sync_channel::<Shot<F::Picture>>(F::PICTURES);
    let (returned, free) = channel::<F::Picture>();
    for _ in 0..F::PICTURES {
        let _ = returned.send(filming.picture());
    }
    let pressing = Encoder {
        encoder,
        plan,
        mixdown,
        size,
        report: Arc::clone(report),
        cancel: Arc::clone(cancel),
    };
    let encoder = std::thread::Builder::new()
        .name("rikka-animator-encode".to_owned())
        .spawn(move || pressing.run(&receiver, &returned))
        .map_err(ExportError::Thread)?;

    let rendered = render(&mut filming, &plan, &anchors, &shots, &free, cancel);
    drop(shots);
    let encoded = encoder.join().unwrap_or(Err(ExportError::EncoderPanicked));
    drop(free);
    if cancel.load(Ordering::Relaxed) {
        return Ok(None);
    }

    match (rendered, encoded) {
        (Err(Halt::Cancelled), _) | (Ok(()), Ok(None)) => Ok(None),
        (Err(Halt::Failed(error)), _) => Err(error.into()),
        (_, Err(error)) => Err(error),
        (Err(Halt::Encoder), Ok(_)) => Err(ExportError::EncoderStopped),
        (Ok(()), Ok(Some(encoded))) => Ok(Some(Summary {
            path,
            frames: encoded.frames,
            duration: encoded.duration,
            sound: encoded.audio,
            backend: Some(backend),
            undecodable,
        })),
    }
}

fn render<F: Filming>(
    filming: &mut F,
    plan: &Plan,
    anchors: &[Source],
    shots: &SyncSender<Shot<F::Picture>>,
    free: &Receiver<F::Picture>,
    cancel: &AtomicBool,
) -> Result<(), Halt> {
    let mut waiting: VecDeque<Shot<F::Picture>> = VecDeque::with_capacity(F::PICTURES);
    let deliver = |filming: &mut F, mut shot: Shot<F::Picture>| {
        filming.develop(&mut shot.picture).map_err(Halt::Failed)?;
        shots.send(shot).map_err(|_| Halt::Encoder)
    };
    for index in 0..plan.frames() {
        if cancel.load(Ordering::Relaxed) {
            return Err(Halt::Cancelled);
        }
        let mut picture = loop {
            match free.try_recv() {
                Ok(picture) => break picture,
                Err(TryRecvError::Empty) => match waiting.pop_front() {
                    Some(oldest) => deliver(filming, oldest)?,
                    None => break free.recv().map_err(|_| Halt::Encoder)?,
                },
                Err(TryRecvError::Disconnected) => return Err(Halt::Encoder),
            }
        };
        let time = plan.time(index);
        let poses = filming
            .shoot(time, anchors, &mut picture)
            .map_err(Halt::Failed)?;
        waiting.push_back(Shot { picture, poses });
        if waiting.len() > F::AHEAD
            && let Some(oldest) = waiting.pop_front()
        {
            deliver(filming, oldest)?;
        }
    }
    while let Some(oldest) = waiting.pop_front() {
        deliver(filming, oldest)?;
    }
    Ok(())
}

fn config(export: &Export, sound: Option<MixLayout>) -> EncoderConfig {
    let encoding = export.encoding;
    let rate = encoding.rate.control(encoding.quality, encoding.bitrate);
    let config = EncoderConfig::new(export.resolution.width(), export.resolution.height())
        .frame_rate_rational(
            encoding.frame_rate.numerator(),
            encoding.frame_rate.denominator(),
        )
        .codec(encoding.codec)
        .backend(encoding.encoder)
        .rate(rate)
        .speed(encoding.speed)
        .fast_start();
    let config = match export.sphere {
        Some(sphere) => config.spherical(sphere.spherical()),
        None => config,
    };
    let Some(layout) = sound else {
        return config;
    };
    let audio = match layout {
        MixLayout::Stereo => AudioConfig::new(MIX_RATE, MIX_CHANNELS),
        MixLayout::Ambisonic => AudioConfig::ambisonic(MIX_RATE, true),
    };
    config.audio(audio.bitrate(u64::from(sound_bitrate(layout, encoding.sound_bitrate)) * KILO))
}
