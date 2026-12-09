mod details;
mod draft;
mod progress;
mod sheet;
mod wording;

use rikka_app::prelude::*;

use crate::editor::VideoEditor;

pub(crate) use draft::{Exporting, Opening};

pub(crate) fn view(editor: &VideoEditor) -> Vec<Element> {
    if let Some(job) = editor.job() {
        return progress::sheet(editor, job);
    }
    match editor.exporting() {
        Some(exporting) => sheet::sheet(editor, exporting),
        None => Vec::new(),
    }
}
