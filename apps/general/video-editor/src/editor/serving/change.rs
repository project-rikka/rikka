use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use rikka_app::prelude::*;
use rikka_tool::Reply;
use tokio::sync::oneshot;
use video_editor_analysis::Analyses;
use video_editor_assistant::{
    ClipRef, EditOrder, Frames, Needs, Provided, Source, Time, ViewOrder, compose, needs,
};
use video_editor_project::{ClipId, Timecode};

use super::{Answer, reply};
use crate::editor::VideoEditor;

type Gathered = (Result<Provided, String>, EditOrder, Answer);

struct Hearings {
    analyses: Arc<Analyses>,
    clips: Vec<(ClipRef, PathBuf, Range<Duration>)>,
}

impl VideoEditor {
    pub(super) fn change(&mut self, change: EditOrder, answer: Answer) {
        if let Err(refusal) = self.ready() {
            return reply(answer, Err(refusal));
        }
        let needs = needs(self.project(), &change);
        if needs == Needs::default() {
            return self.land(&change, &Provided::default(), answer);
        }
        let hearings = match needs.loudness.is_empty() {
            true => None,
            false => match self.hearings(&needs.loudness) {
                Ok(hearings) => Some(hearings),
                Err(refusal) => return reply(answer, Err(refusal)),
            },
        };
        skip_view();
        spawn(
            async move { (gather(needs.paths, hearings).await, change, answer) },
            |editor: &mut VideoEditor, (gathered, change, answer): Gathered| match gathered {
                Ok(provided) => editor.land(&change, &provided, answer),
                Err(refusal) => reply(answer, Err(format!("Nothing was changed.\n{refusal}"))),
            },
        );
    }

    fn hearings(&self, clips: &[ClipRef]) -> Result<Hearings, String> {
        let project = self.project();
        let rate = project.rate();
        let mut heard = Vec::with_capacity(clips.len());
        for clip in clips {
            let ClipRef::Id(id) = clip else {
                continue;
            };
            let (_, found) = project
                .locate(ClipId::from_number(*id))
                .ok_or_else(|| format!("there is no clip {clip}"))?;
            let media = found
                .media()
                .and_then(|media| project.media(media))
                .ok_or_else(|| format!("{clip} is no footage"))?;
            let first = found.source_in();
            let past = found.source_at(found.end() - 1) + 1;
            heard.push((
                clip.clone(),
                media.path().to_path_buf(),
                rate.start_of(first)..rate.start_of(past),
            ));
        }
        Ok(Hearings {
            analyses: self.analyser()?,
            clips: heard,
        })
    }

    fn land(&mut self, change: &EditOrder, provided: &Provided, answer: Answer) {
        if let Err(refusal) = self.ready() {
            return reply(answer, Err(refusal));
        }
        let answer = self.catching_up(answer);
        let composed = match compose(self.project(), self.transport.frame(), change, provided) {
            Ok(composed) => composed,
            Err(refusal) => return reply(answer, Err(format!("Nothing was changed.\n{refusal}"))),
        };
        let rate = self.project().rate();
        let frame = self.transport.frame();
        let changed = self.document.commit(composed.project, &change.name);
        if changed {
            self.note_seen();
            self.adopt_selection(&composed.selected);
            self.changed();
            if self.project().rate() != rate {
                self.follow_rate(rate, frame);
            }
            if let Some(frame) = composed.frame {
                self.place_playhead(frame);
            }
        }
        let project = self.project();
        let mut text = match changed {
            true => format!("\"{}\" is one undo step.\n", change.name),
            false => "Nothing changed.\n".to_owned(),
        };
        for note in &composed.notes {
            text.push_str(note);
            text.push('\n');
        }
        text.push_str(&format!(
            "The project now lasts {} ({} frames).",
            Timecode::from_frame(project.end(), project.rate()),
            project.end()
        ));
        let Some(view) = change.view.as_ref().filter(|_| !project.is_empty()) else {
            return reply(answer, Ok(Reply::new(text)));
        };
        let frames = view.frames.clone().unwrap_or_else(|| {
            Frames::At(composed.changed.iter().copied().map(Time::Frame).collect())
        });
        self.show_landed(
            &ViewOrder {
                source: Source::Program,
                frames,
                width: view.width,
            },
            text,
            answer,
        );
    }
}

async fn gather(paths: Vec<PathBuf>, hearings: Option<Hearings>) -> Result<Provided, String> {
    let mut provided = Provided::default();
    if !paths.is_empty() {
        let probed = tokio::task::spawn_blocking(move || {
            paths
                .into_iter()
                .map(|path| {
                    let probed = crate::probe::footage(&path)
                        .map_err(|error| format!("{} cannot be used: {error}", path.display()));
                    (path, probed)
                })
                .collect::<Vec<_>>()
        })
        .await
        .map_err(|error| format!("probing stopped: {error}"))?;
        for (path, media) in probed {
            provided.media.insert(path, media?);
        }
    }
    if let Some(Hearings { analyses, clips }) = hearings {
        let asked: Vec<_> = clips
            .into_iter()
            .map(|(clip, path, span)| {
                let (sender, heard) = oneshot::channel();
                analyses.hearing(&path, move |result| {
                    let _ = sender.send(result);
                });
                (clip, path, span, heard)
            })
            .collect();
        for (clip, path, span, heard) in asked {
            let hearing = heard
                .await
                .map_err(|_| "the analysis stopped".to_owned())?
                .map_err(|error| format!("{}: {error}", path.display()))?;
            provided
                .loudness
                .insert(clip, hearing.loudness.integrated_over(span));
        }
    }
    Ok(provided)
}
