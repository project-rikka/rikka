use std::path::{Path, PathBuf};

use rikka_app::prelude::*;
use rikka_tool::Reply;
use video_editor_assistant::{
    HistoryOrder, NewOrder, OpenOrder, ShowOrder, SubtitleFormat, SubtitlesOrder, subtitles,
};
use video_editor_project::{Change, Document, Since, Timecode};

use super::reads::answered;
use super::{Answer, ServeResult, reply};
use crate::editor::VideoEditor;
use crate::wording;

impl VideoEditor {
    pub(super) fn show_for(&mut self, order: &ShowOrder) -> ServeResult {
        self.ready()?;
        if let Some(clips) = &order.select {
            let clips = clips
                .iter()
                .map(|clip| {
                    self.clip_called(clip)
                        .ok_or_else(|| format!("there is no clip {clip}"))
                })
                .collect::<Result<Vec<_>, String>>()?;
            self.adopt_selection(&clips);
        }
        if let Some(at) = &order.at {
            let frame = at.frame(&self.clock())?;
            self.place_playhead(frame);
        }
        if let Some(play) = order.play
            && play != self.transport.is_playing()
        {
            self.play_pause();
        }
        Ok(Reply::new(format!(
            "The playhead is at {}{}.",
            self.clock().stamp(self.transport.frame()),
            match self.transport.is_playing() {
                true => ", playing",
                false => "",
            }
        )))
    }

    pub(super) fn write_subtitles(&mut self, order: SubtitlesOrder, answer: Answer) {
        skip_view();
        let file = SubtitleFormat::for_path(&order.path)
            .and_then(|format| subtitles(self.project(), order.layer, format));
        let file = match file {
            Ok(file) => file,
            Err(refusal) => return reply(answer, Err(refusal)),
        };
        spawn_blocking(
            move || (written(&order.path, order.overwrite, &file), answer),
            answered,
        );
    }

    pub(in crate::editor) fn note_seen(&mut self) {
        self.seen = Some(self.document.trail());
    }

    pub(super) fn news(&self) -> Option<String> {
        let made = self.document.since(self.seen.as_ref()?)?;
        let named = |changes: &[Change]| {
            changes
                .iter()
                .map(|change| format!("\"{}\"", wording::change(change)))
                .collect::<Vec<String>>()
                .join(", ")
        };
        Some(match made {
            Since::Made(changes) => {
                format!("Since your last call the person made: {}.", named(&changes))
            }
            Since::Replaced => {
                "Since your last call the person opened another project; read it again.".to_owned()
            }
            Since::Moved => {
                "Since your last call the person undid or redid some steps; read the project again."
                    .to_owned()
            }
        })
    }

    fn listed(&self, most: usize) -> Reply {
        let past = self.document.past();
        let skipped = past.len().saturating_sub(most);
        let mut text = String::from("Latest steps, the last one undone first:");
        for change in &past[skipped..] {
            text.push_str(&format!("\n- {}", wording::change(change)));
        }
        if past.is_empty() {
            text.push_str(" none");
        }
        if let Some(next) = self.document.redoable() {
            text.push_str(&format!(
                "\nRedo would bring back: {}",
                wording::change(next)
            ));
        }
        Reply::new(text)
    }

    pub(super) fn travel(&mut self, order: HistoryOrder, answer: Answer) {
        if let HistoryOrder::List(most) = order {
            skip_view();
            return reply(answer, Ok(self.listed(most as usize)));
        }
        if let Err(refusal) = self.ready() {
            return reply(answer, Err(refusal));
        }
        let (steps, undoing) = match order {
            HistoryOrder::Undo(steps) => (steps, true),
            HistoryOrder::Redo(steps) | HistoryOrder::List(steps) => (steps, false),
        };
        let mut moved = Vec::new();
        for _ in 0..steps {
            let change = match undoing {
                true => self.undo(),
                false => self.redo(),
            };
            match change {
                Some(change) => moved.push(wording::change(&change).to_string()),
                None => break,
            }
        }
        if moved.is_empty() {
            skip_view();
            return reply(
                answer,
                Err(format!(
                    "there is nothing to {}",
                    match undoing {
                        true => "undo",
                        false => "redo",
                    }
                )),
            );
        }
        self.note_seen();
        reply(
            answer,
            Ok(Reply::new(format!(
                "{} {}.",
                match undoing {
                    true => "Undid",
                    false => "Redid",
                },
                moved.join(", ")
            ))),
        );
    }

    pub(super) fn save_for(&mut self, path: Option<PathBuf>, answer: Answer) {
        let target = path.or_else(|| self.document.path().map(Path::to_path_buf));
        match target {
            Some(target) => self.write(target, Some(answer)),
            None => {
                skip_view();
                reply(
                    answer,
                    Err("the project has no file yet; give `path`".to_owned()),
                );
            }
        }
    }

    pub(super) fn open_for(&mut self, order: OpenOrder, answer: Answer) {
        if let Err(refusal) = self.replaceable(order.discard) {
            return reply(answer, Err(refusal));
        }
        self.open_project(order.path, Some(answer));
    }

    pub(super) fn start_over_for(&mut self, order: NewOrder, answer: Answer) {
        if let Err(refusal) = self.replaceable(order.discard) {
            return reply(answer, Err(refusal));
        }
        self.hold(Document::new());
        self.note_seen();
        reply(answer, Ok(Reply::new("Started an empty project.")));
    }

    fn replaceable(&mut self, discard: bool) -> Result<(), String> {
        self.ready()?;
        match self.is_modified() && !discard {
            true => Err(
                "the open project has unsaved changes; save it first, or pass `discard` to lose them"
                    .to_owned(),
            ),
            false => Ok(()),
        }
    }

    pub(in crate::editor) fn opened(&self) -> Reply {
        let project = self.project();
        let format = project.format();
        Reply::new(format!(
            "Opened \"{}\": {}×{} at {} fps, {} long, {} clip(s). Read it with Project; when media are missing the person is asked to find them.",
            self.name(),
            format.width,
            format.height,
            rikka_prompt::number(project.rate().per_second()),
            Timecode::from_frame(project.end(), project.rate()),
            project.clips().count()
        ))
    }
}

fn written(path: &Path, overwrite: bool, file: &str) -> ServeResult {
    if path.exists() && !overwrite {
        return Err(format!(
            "{} is there already; pass `overwrite` to replace it",
            path.display()
        ));
    }
    rikka_fs::replace(path, file)
        .map_err(|error| format!("{} cannot be written: {error}", path.display()))?;
    Ok(Reply::new(format!(
        "Wrote the captions to {}.",
        path.display()
    )))
}
