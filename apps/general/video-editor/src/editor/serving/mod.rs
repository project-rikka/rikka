mod change;
mod export;
mod files;
mod reads;
mod view;

use std::path::Path;
use std::sync::{Arc, OnceLock};

use rikka_app::prelude::*;
use rikka_assist::Documents;
use rikka_tool::Reply;
use video_editor_analysis::Analyses;
use video_editor_assistant::{Clock, Order};

use super::VideoEditor;
use crate::assistant;
pub(super) use export::exported;

pub(crate) type ServeResult = Result<Reply, String>;
pub(crate) type Answer = rikka_assist::Answer<String>;

pub(super) fn reply(answer: Answer, result: ServeResult) {
    answer.send(result);
}

fn analyses() -> Option<Arc<Analyses>> {
    static SHARED: OnceLock<Option<Arc<Analyses>>> = OnceLock::new();
    SHARED
        .get_or_init(|| {
            let cache = rikka_dirs::Paths::resolve()
                .inspect_err(|error| tracing::debug!(%error, "analysis cache unavailable"))
                .ok()
                .map(|paths| paths.cache_dir().join("video-editor").join("analysis"));
            Analyses::new(cache)
                .inspect_err(|error| tracing::warn!(%error, "footage analysis unavailable"))
                .ok()
                .map(Arc::new)
        })
        .clone()
}

impl VideoEditor {
    pub(super) fn offer(&mut self) {
        self.seat = assistant::seat(self.sender.clone(), self.name());
    }

    pub(crate) fn focused(&mut self) {
        if let Some(seat) = &self.seat {
            seat.mark_active();
        }
        skip_view();
    }

    pub(crate) fn documents(&self) -> Documents {
        Documents::of([(self.document.path().map(Path::to_owned), self.is_modified())])
    }

    pub(super) fn retitle(&self) {
        if let Some(seat) = &self.seat {
            seat.set_title(self.name());
        }
    }

    pub(crate) fn serve(&mut self, order: Order, answer: Answer) {
        let answer = self.catching_up(answer);
        match order {
            Order::Project(order) => {
                skip_view();
                reply(answer, self.describe(&order));
            }
            Order::Media(paths) => self.examine(paths, answer),
            Order::Shots(order) => self.find_shots(order, answer),
            Order::Listen(order) => self.listen(order, answer),
            Order::View(order) => self.show_frames(order, answer),
            Order::Edit(order) => self.change(order, answer),
            Order::Show(order) => reply(answer, self.show_for(&order)),
            Order::Fonts(search) => {
                skip_view();
                reply(
                    answer,
                    rikka_assist_fonts::listed(search.as_deref()).map(Reply::new),
                );
            }
            Order::Subtitles(order) => self.write_subtitles(order, answer),
            Order::History(order) => self.travel(order, answer),
            Order::Save(path) => self.save_for(path, answer),
            Order::Open(order) => self.open_for(order, answer),
            Order::New(order) => self.start_over_for(order, answer),
            Order::Export(order) => self.export_for(order, answer),
        }
    }

    fn catching_up(&mut self, answer: Answer) -> Answer {
        let answer = answer.telling(self.news());
        self.note_seen();
        answer
    }

    fn ready(&mut self) -> Result<(), String> {
        if self.unsaved_prompt.is_some() {
            return Err(
                "the person is deciding whether to save; try again once they have".to_owned(),
            );
        }
        if self.sheet.is_some() {
            return Err(
                "a dialog is open in Video Editor; ask the person to finish or close it".to_owned(),
            );
        }
        self.close_export();
        if self.job.is_some() {
            return Err("an export is running; wait for it to finish".to_owned());
        }
        self.commit_marker();
        self.commit_text();
        self.live.settle();
        Ok(())
    }

    fn clock(&self) -> Clock {
        Clock::of_project(self.project(), self.transport.frame())
    }

    fn analyser(&self) -> Result<Arc<Analyses>, String> {
        analyses().ok_or_else(|| "footage analysis could not start on this machine".to_owned())
    }
}
