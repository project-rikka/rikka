use std::path::Path;
use std::sync::Arc;

use rikka_types::CancelToken;
use rikka_video::{AudioConfig, AudioSink};
use video_editor_project::Project;

use super::{KILO, Progress, Report, Reporter, Summary};
use crate::error::Result;
use crate::mixdown::{CHANNELS, Mixdown};
use crate::output::OutputFile;
use crate::plan::Plan;
use crate::settings::Audio;
use crate::span::Span;

fn open_sink(audio: &Audio, path: &Path) -> Result<AudioSink> {
    let config =
        AudioConfig::new(audio.sample_rate, CHANNELS).bitrate(u64::from(audio.bitrate) * KILO);
    Ok(AudioSink::create(path, audio.codec, config, audio.depth)?)
}

pub(super) fn tape(
    project: &Arc<Project>,
    span: Span,
    audio: &Audio,
    output: OutputFile,
    report: &Reporter,
    cancel: &CancelToken,
) -> Result<Option<Summary>> {
    let plan = Plan::new(span, project.rate(), project.rate());
    let mut sink = open_sink(audio, output.draft())?;
    report(Report::Opened { backend: None });
    let mut mixdown = Mixdown::new(Arc::clone(project), span.first(), audio.sample_rate);
    let total = plan.frames();
    let mut progress = Progress::new(report, total);
    let mut samples = Vec::new();
    for index in 0..total {
        if cancel.is_cancelled() {
            return Ok(None);
        }
        let range = plan.samples(index, audio.sample_rate);
        samples.resize(
            (range.end - range.start) as usize * usize::from(CHANNELS),
            0.0,
        );
        mixdown.fill(&mut samples);
        sink.write(&samples)?;
        progress.tick(index + 1);
    }
    report(Report::Finishing);
    sink.finish()?;
    Ok(Some(Summary {
        path: output.commit()?,
        duration: plan.duration(),
        frames: total,
        backend: None,
        sound: true,
        undecodable: mixdown.undecodable().len(),
        offline: 0,
    }))
}
