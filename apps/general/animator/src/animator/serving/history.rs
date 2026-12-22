use animator_assistant::HistoryRequest;
use animator_cast::Subject;
use animator_edit::{Position, Recorded, Since};
use rikka_tool::Reply;
use serde_json::json;

use super::{ServeError, ToolResult};
use crate::animator::Animator;
use crate::animator::edit::Edit;

const LISTED: usize = 30;

#[derive(Debug)]
pub(crate) struct Seen {
    position: Position,
    figures: Vec<String>,
}

impl Animator {
    fn figure_names(&self) -> Vec<String> {
        self.handles().into_iter().map(|(name, _)| name).collect()
    }

    pub(super) fn note_seen(&mut self) {
        self.seen = Some(Seen {
            position: self.history.position(),
            figures: self.figure_names(),
        });
    }

    pub(super) fn news(&self) -> Option<String> {
        let seen = self.seen.as_ref()?;
        let figures = self.figure_names();
        let mut done: Vec<String> = Vec::new();
        let changed = |from: &[String], to: &[String]| -> Vec<String> {
            to.iter()
                .filter(|name| !from.contains(name))
                .map(|name| format!("\"{name}\""))
                .collect()
        };
        for (verb, names) in [
            ("added", changed(&seen.figures, &figures)),
            ("removed", changed(&figures, &seen.figures)),
        ] {
            if !names.is_empty() {
                done.push(format!("{verb} {}", names.join(", ")));
            }
        }
        match self.history.since(seen.position) {
            Some(Since::Made(steps)) if !steps.is_empty() => {
                let steps: Vec<String> = steps.iter().map(|step| self.step_said(step)).collect();
                done.push(format!("changed {}", steps.join(", ")));
            }
            Some(Since::Moved) if done.is_empty() => {
                done.push("undid steps or opened another scene; read the scene again".to_owned());
            }
            Some(_) | None => {}
        }
        (!done.is_empty()).then(|| format!("Since your last call the person {}.", done.join("; ")))
    }

    fn edited(&self, subject: Subject, edit: &Edit) -> String {
        let subject = match edit {
            Edit::Mode(_) => return "the editing mode".to_owned(),
            Edit::Output(_) => return "the picture size".to_owned(),
            Edit::Reference(_) => return "the reference video".to_owned(),
            Edit::Sound(_) => return "sound".to_owned(),
            Edit::Keys(_) | Edit::Replaced(_) | Edit::Cloth(_) | Edit::Physics(_) => self
                .subject_named(subject)
                .unwrap_or_else(|| "a subject that is gone".to_owned()),
        };
        match edit {
            Edit::Keys(_) => format!("keys of {subject}"),
            Edit::Cloth(_) => format!("cloth of {subject}"),
            Edit::Physics(_) => format!("physics of {subject}"),
            _ => subject,
        }
    }

    fn step_said(&self, step: &Recorded<'_, Subject, Edit>) -> String {
        if let Some(name) = step.name {
            return format!("\"{name}\"");
        }
        let mut edited: Vec<String> = Vec::new();
        for (subject, edit) in step.edits {
            let said = self.edited(*subject, edit);
            if !edited.contains(&said) {
                edited.push(said);
            }
        }
        edited.join(" and ")
    }

    pub(super) fn travel(&mut self, request: HistoryRequest) -> ToolResult {
        let (steps, back) = match request {
            HistoryRequest::List => return Ok(self.list_history()),
            HistoryRequest::Undo(steps) => (steps as usize, true),
            HistoryRequest::Redo(steps) => (steps as usize, false),
        };
        self.settled()?;
        let said: Vec<String> = match back {
            true => self
                .history
                .past()
                .rev()
                .take(steps)
                .map(|step| self.step_said(&step))
                .collect(),
            false => self
                .history
                .future()
                .take(steps)
                .map(|step| self.step_said(&step))
                .collect(),
        };
        if said.is_empty() {
            return Err(match back {
                true => ServeError::NothingToUndo,
                false => ServeError::NothingToRedo,
            });
        }
        for _ in 0..said.len() {
            match back {
                true => self.undo(),
                false => self.redo(),
            }
        }
        let verb = if back { "Undid" } else { "Redid" };
        Ok(Reply::new(format!("{verb} {}.", said.join(", "))))
    }

    fn list_history(&self) -> Reply {
        let done: Vec<String> = self
            .history
            .past()
            .rev()
            .take(LISTED)
            .map(|step| self.step_said(&step))
            .collect();
        let undone: Vec<String> = self
            .history
            .future()
            .take(LISTED)
            .map(|step| self.step_said(&step))
            .collect();
        Reply::json(&json!({
            "undo": done,
            "earlier": self.history.past().count() - done.len(),
            "redo": undone,
        }))
    }
}
