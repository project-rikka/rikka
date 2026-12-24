use std::path::PathBuf;

use crate::body::Body;
use crate::change::Change;
use crate::edit::{Edit, subject};
use crate::edited::Edited;
use crate::eol::Returns;
use crate::error::{Error, Result};
use crate::excerpt::Excerpt;
use crate::files::Files;
use crate::history::History;
use crate::matching::{self, Found};
use crate::rewrite;
use crate::seam;
use crate::text::joined_lines;
use crate::writer::{self, Precondition};

#[derive(Debug)]
pub struct EditRequest<'a> {
    pub path: &'a str,
    pub edits: Vec<Edit>,
}

#[derive(Debug)]
pub struct EditOutcome {
    pub path: PathBuf,
    pub summary: String,
    pub excerpt: Excerpt,
    pub change: Change,
}

impl Files {
    pub fn edit(&self, request: &EditRequest<'_>) -> Result<EditOutcome> {
        self.edit_recorded(request, None)
    }

    pub(crate) fn edit_recorded(
        &self,
        request: &EditRequest<'_>,
        history: Option<&History>,
    ) -> Result<EditOutcome> {
        if request.edits.is_empty() {
            return Err(Error::NoEdits);
        }

        let path = self.resolve_inside(request.path)?;
        let relative_path = self.relative_path(&path);

        let lock = self.path_lock(&path);
        let _guard = lock.lock();

        let (bytes, text) = self.read_text(&path, &relative_path)?;
        let (before, returns) = Returns::strip(text.lines());
        let body = Body::new(&before, text.ends_with_newline());

        let matched = matching::find(&relative_path, &body, &request.edits)?;
        let replacements = rewrite::order(&relative_path, &body, matched.replacements)?;
        seam::check_echoes(&relative_path, &body, &replacements, request.edits.len())?;
        let rewritten = rewrite::apply(&body, &replacements);
        let newline = text.ends_with_newline() || rewritten.ends_with('\n');

        let edited = Edited::apply(&relative_path, before, &returns, joined_lines(&rewritten));
        if edited.is_unchanged() && newline == text.ends_with_newline() {
            return Err(Error::Unchanged {
                path: relative_path.clone(),
                report: "The edits leave the file as it is.".to_owned(),
            });
        }
        let result = text.with_exact_content(&edited.content(newline));
        edited.check_syntax(&path, text.content(), result.content())?;

        if let Some(history) = history {
            history.record(&path, Some(&bytes))?;
        }
        writer::write(&path, &result.render(), &Precondition::Exactly(&bytes))?;

        let (before, after) = (edited.before.len(), edited.after.len());
        Ok(EditOutcome {
            summary: format!(
                "ok {relative_path} ({after} lines, {:+}){}",
                after as isize - before as isize,
                notes(&matched.found)
            ),
            excerpt: edited.excerpt_after(),
            change: edited.change(),
            path,
        })
    }
}

fn notes(found: &[Found]) -> String {
    let found_count = found.len();
    found
        .iter()
        .enumerate()
        .filter_map(|(index, found)| {
            let replaced = found.replaced.map(|count| match count {
                1 => "replaced 1 occurrence".to_owned(),
                _ => format!("replaced {count} occurrences"),
            });
            let how = found.tier.describe().map(|how| format!("matched {how}"));
            let parts: Vec<String> = replaced.into_iter().chain(how).collect();
            let subject = subject(index, found_count);
            (!parts.is_empty()).then(|| format!("; {subject} {}", parts.join(", ")))
        })
        .collect()
}
