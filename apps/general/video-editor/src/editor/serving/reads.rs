use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use rikka_app::prelude::*;
use rikka_media_format::Kind;
use rikka_tool::{Image, Media as Shown, Reply};
use tokio::sync::oneshot;
use video_editor_analysis::{Analyses, Hearing, Shots};
use video_editor_assistant::{
    ClipRef, Clock, ListenOrder, MediaRef, ProjectOrder, ProjectView, ShotsOrder, Source,
    describe_clip, describe_hearing, describe_media, describe_project, describe_shots,
};
use video_editor_project::{ClipId, Media, Rate};

use super::view::file_sheet;
use super::{Answer, ServeResult, reply};
use crate::editor::VideoEditor;

const MOST_SHOTS: usize = 48;
const MOST_LISTED: usize = 200;

pub(super) struct Resolved {
    pub(super) path: PathBuf,
    pub(super) media: Option<Media>,
}

impl VideoEditor {
    pub(super) fn describe(&self, order: &ProjectOrder) -> ServeResult {
        let project = self.project();
        let playhead = self.transport.frame();
        if let Some(clip) = &order.clip {
            return self
                .clip_called(clip)
                .and_then(|id| describe_clip(project, playhead, id))
                .map(Reply::new)
                .ok_or_else(|| format!("there is no clip {clip}; read the project again"));
        }
        let span = order
            .span
            .as_ref()
            .map(|span| span.frames(&self.clock()))
            .transpose()?;
        let view = ProjectView {
            project,
            title: &self.name(),
            saved: !self.is_modified(),
            playhead,
            selected: self.selected(),
            offline: self.offline(),
        };
        Ok(Reply::new(describe_project(&view, span)))
    }

    pub(super) fn clip_called(&self, clip: &ClipRef) -> Option<ClipId> {
        match clip {
            ClipRef::Id(id) => {
                let id = ClipId::from_number(*id);
                self.project().locate(id).map(|_| id)
            }
            ClipRef::Label(_) => None,
        }
    }

    pub(super) fn resolve(&self, media: &MediaRef) -> Result<Resolved, String> {
        let found = media.find(self.project()).cloned();
        match (media, found) {
            (_, Some(found)) => Ok(Resolved {
                path: found.path().to_path_buf(),
                media: Some(found),
            }),
            (MediaRef::Path(path), None) => Ok(Resolved {
                path: path.clone(),
                media: None,
            }),
            (MediaRef::Id(number), None) => Err(format!("there is no media m{number}")),
        }
    }

    pub(super) fn examine(&mut self, paths: Vec<PathBuf>, answer: Answer) {
        skip_view();
        let rate = self.project().rate();
        let analyses = super::analyses();
        let known: Vec<Media> = match paths.is_empty() {
            true => self
                .project()
                .all_media()
                .map(|(_, media)| media.clone())
                .collect(),
            false => Vec::new(),
        };
        spawn_blocking(
            move || (examined(&paths, &known, rate, analyses.as_deref()), answer),
            answered,
        );
    }

    pub(super) fn find_shots(&mut self, order: ShotsOrder, answer: Answer) {
        skip_view();
        let resolved = match self.resolve(&order.media) {
            Ok(resolved) => resolved,
            Err(refusal) => return reply(answer, Err(refusal)),
        };
        let analyses = match self.analyser() {
            Ok(analyses) => analyses,
            Err(refusal) => return reply(answer, Err(refusal)),
        };
        let rate = self.project().rate();
        spawn(
            async move { (shots(analyses, resolved, order, rate).await, answer) },
            answered,
        );
    }

    pub(super) fn listen(&mut self, order: ListenOrder, answer: Answer) {
        skip_view();
        let analyses = match self.analyser() {
            Ok(analyses) => analyses,
            Err(refusal) => return reply(answer, Err(refusal)),
        };
        let clock = self.clock();
        match &order.source {
            Source::Program => {
                if self.project().is_empty() {
                    return reply(answer, Err("the timeline is empty".to_owned()));
                }
                let span = match &order.span {
                    Some(span) => span.frames(&clock),
                    None => Ok(0..self.project().end()),
                };
                let span = match span {
                    Ok(span) => span,
                    Err(refusal) => return reply(answer, Err(refusal)),
                };
                let what = format!(
                    "The program from {} to {}",
                    clock.timecode(span.start),
                    clock.timecode(span.end)
                );
                let offset = span.start;
                analyses.program(Arc::clone(self.project()), span, move |result| {
                    reply(
                        answer,
                        result
                            .map(|hearing| {
                                Reply::new(describe_hearing(
                                    &hearing, &order, &clock, offset, None, &what,
                                ))
                            })
                            .map_err(|error| error.to_string()),
                    );
                });
            }
            Source::Media(media) => {
                let resolved = match self.resolve(media) {
                    Ok(resolved) => resolved,
                    Err(refusal) => return reply(answer, Err(refusal)),
                };
                let frames = resolved
                    .media
                    .as_ref()
                    .map_or(i64::MAX / 4, |media| media.frames(clock.rate));
                let source = Clock::of_media(clock.rate, frames);
                let window = match &order.span {
                    Some(span) => match span.frames(&source) {
                        Ok(span) => {
                            Some(clock.rate.start_of(span.start)..clock.rate.start_of(span.end))
                        }
                        Err(refusal) => return reply(answer, Err(refusal)),
                    },
                    None => None,
                };
                let what = format!("{}", resolved.path.display());
                analyses.hearing(&resolved.path, move |result: Result<Arc<Hearing>, _>| {
                    reply(
                        answer,
                        result
                            .map(|hearing| {
                                Reply::new(describe_hearing(
                                    &hearing, &order, &source, 0, window, &what,
                                ))
                            })
                            .map_err(|error| error.to_string()),
                    );
                });
            }
        }
    }
}

pub(super) fn answered(_: &mut VideoEditor, (result, answer): (ServeResult, Answer)) {
    skip_view();
    reply(answer, result);
}

async fn shots(
    analyses: Arc<Analyses>,
    resolved: Resolved,
    order: ShotsOrder,
    rate: Rate,
) -> ServeResult {
    let media_rate = match &resolved.media {
        Some(media) => media
            .picture()
            .map(|picture| picture.rate)
            .ok_or_else(|| format!("{} has no picture", resolved.path.display()))?,
        None => {
            let path = resolved.path.clone();
            tokio::task::spawn_blocking(move || crate::probe::footage(&path))
                .await
                .map_err(|error| error.to_string())?
                .map_err(|error| format!("{}: {error}", resolved.path.display()))?
                .picture()
                .map(|picture| picture.rate)
                .ok_or_else(|| format!("{} has no picture", resolved.path.display()))?
        }
    };
    let (sender, found) = oneshot::channel();
    analyses.shots(&resolved.path, media_rate.per_second(), move |result| {
        let _ = sender.send(result);
    });
    let shots = found
        .await
        .map_err(|_| "the analysis stopped".to_owned())?
        .map_err(|error| error.to_string())?;
    let clock = Clock::of_media(
        rate,
        rate.frames_in(Duration::from_secs_f64(shots.frames as f64 / shots.rate)),
    );
    let text = describe_shots(&shots, &clock);
    if !order.sheet {
        return Ok(Reply::new(text));
    }
    let path = resolved.path.clone();
    let width = order.width;
    let sheet = tokio::task::spawn_blocking(move || shot_sheet(&path, &shots, &clock, width))
        .await
        .map_err(|error| error.to_string())??;
    Ok(Reply::new(text).display(Image::inline(Shown::Png, sheet)))
}

fn shot_sheet(path: &Path, shots: &Shots, clock: &Clock, width: u32) -> Result<Vec<u8>, String> {
    let moments: Vec<(Duration, String)> = shots
        .spans()
        .iter()
        .take(MOST_SHOTS)
        .enumerate()
        .map(|(index, span)| {
            (
                span.start + (span.end - span.start) / 2,
                format!(
                    "{} · {}",
                    index + 1,
                    clock.timecode(clock.rate.frames_in(span.start))
                ),
            )
        })
        .collect();
    file_sheet(path, &moments, width).map(|(png, _)| png)
}

fn examined(
    paths: &[PathBuf],
    known: &[Media],
    rate: Rate,
    analyses: Option<&Analyses>,
) -> ServeResult {
    let analysed = |path: &Path| match analyses {
        Some(analyses) => {
            let mut done = Vec::new();
            if analyses.has_shots(path) {
                done.push("shots");
            }
            if analyses.has_hearing(path) {
                done.push("sound");
            }
            match done.is_empty() {
                true => String::new(),
                false => format!(" · analysed: {}", done.join(", ")),
            }
        }
        None => String::new(),
    };
    if paths.is_empty() {
        let lines: Vec<String> = known
            .iter()
            .map(|media| format!("{}{}", describe_media(media, rate), analysed(media.path())))
            .collect();
        return Ok(Reply::new(match lines.is_empty() {
            true => "The project uses no media yet.".to_owned(),
            false => format!("Media in the project:\n{}", lines.join("\n")),
        }));
    }
    let mut files = Vec::new();
    for path in paths {
        match path.is_dir() {
            true => {
                let mut found: Vec<PathBuf> = std::fs::read_dir(path)
                    .map_err(|error| format!("{} cannot be listed: {error}", path.display()))?
                    .filter_map(|entry| entry.ok().map(|entry| entry.path()))
                    .filter(|path| {
                        path.is_file()
                            && matches!(
                                rikka_media_format::kind(path),
                                Some(Kind::Movie | Kind::Sound)
                            )
                    })
                    .collect();
                found.sort();
                files.extend(found);
            }
            false => files.push(path.clone()),
        }
    }
    let lines: Vec<String> = files
        .iter()
        .take(MOST_LISTED)
        .map(|path| match crate::probe::footage(path) {
            Ok(media) => format!("{}{}", describe_media(&media, rate), analysed(path)),
            Err(error) => format!("{} · cannot be used: {error}", path.display()),
        })
        .collect();
    let mut text = lines.join("\n");
    if files.len() > MOST_LISTED {
        text.push_str(&format!("\n… {} files in all", files.len()));
    }
    if files.is_empty() {
        text = "No video or sound files there.".to_owned();
    }
    Ok(Reply::new(text))
}
