mod bar;

pub(crate) use bar::bar;

use rikka_app::prelude::*;
use rikka_ui::search::{Action, Step};
use rikka_web::{FindResult, Session};

use crate::shell::Shell;
use browser_model::TabId;
use browser_pages::Internal;

#[derive(Debug, Default)]
pub(crate) struct Find {
    open: bool,
    field: TextDocument,
    query: String,
    matches: Option<u32>,
    current: u32,
    open_count: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FindStep {
    Query(String),
    Next(String),
    Previous(String),
    Finish,
}

impl Find {
    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    pub(crate) fn field(&self) -> &TextDocument {
        &self.field
    }

    pub(crate) fn open_count(&self) -> u64 {
        self.open_count
    }

    pub(crate) fn open(&mut self, seed: Option<&str>) -> Option<FindStep> {
        self.open = true;
        self.open_count += 1;
        if let Some(seed) = seed.filter(|seed| !seed.is_empty() && !seed.contains('\n')) {
            self.field.set_text(seed);
        }
        self.field.select_all();
        self.typed()
    }

    pub(crate) fn typed(&mut self) -> Option<FindStep> {
        let text = self.field.text();
        if text == self.query {
            return None;
        }
        self.query = text.clone();
        self.matches = None;
        self.current = 0;
        Some(match text.is_empty() {
            true => FindStep::Finish,
            false => FindStep::Query(text),
        })
    }

    pub(crate) fn requery(&mut self) -> Option<FindStep> {
        self.query.clear();
        self.typed()
    }

    fn found(&mut self, result: FindResult) -> bool {
        let tally = (result.active.unwrap_or(self.current), result.matches);
        if !self.open || self.query.is_empty() || self.tally() == Some(tally) {
            return false;
        }
        self.current = tally.0.min(tally.1);
        self.matches = Some(tally.1);
        true
    }

    pub(crate) fn step(&mut self, forward: bool) -> Option<FindStep> {
        if !self.open || self.query.is_empty() {
            return None;
        }
        let text = self.query.clone();
        Some(match forward {
            true => FindStep::Next(text),
            false => FindStep::Previous(text),
        })
    }

    pub(crate) fn close(&mut self) -> Option<FindStep> {
        if !self.open {
            return None;
        }
        self.open = false;
        self.query.clear();
        self.matches = None;
        self.current = 0;
        Some(FindStep::Finish)
    }

    pub(crate) fn tally(&self) -> Option<(u32, u32)> {
        self.matches.map(|matches| (self.current, matches))
    }
}

impl Shell {
    pub(crate) fn found(&mut self, tab: TabId, result: FindResult) {
        let page_services = self.browser().page_services();
        let mut requests = page_services.requests_mut();
        if let Some(tab_requests) = requests.quietly(tab)
            && tab_requests.find.found(result)
        {
            requests.edit(tab);
        }
    }

    fn seek(&self, view: &Session, step: FindStep) {
        let (text, backward) = match step {
            FindStep::Query(text) | FindStep::Next(text) => (text, false),
            FindStep::Previous(text) => (text, true),
            FindStep::Finish => {
                view.end_find();
                return;
            }
        };
        let matches_case = self.browser().preferences().find_matches_case();
        view.find(
            rikka_web::Find::text(text)
                .backward(backward)
                .match_case(matches_case),
        );
    }

    fn finding(&mut self, tab: TabId, act: impl FnOnce(&mut Find) -> Option<FindStep>) {
        let seek = {
            let page_services = self.browser().page_services();
            let mut requests = page_services.requests_mut();
            act(&mut requests.edit(tab).find)
        };
        if let (Some(seek), Some(view)) = (seek, self.view_of(tab)) {
            self.seek(&view, seek);
        }
    }

    fn findable(&self) -> Option<TabId> {
        let model = self.model();
        let tab_entry = model.active(self.id())?;
        (tab_entry.internal.is_none() && tab_entry.page().view().is_some()).then_some(tab_entry.id)
    }

    pub(crate) fn find_command(&mut self, step: Option<bool>) {
        let source = self
            .model()
            .active(self.id())
            .is_some_and(|tab_entry| matches!(&*tab_entry.internal, Some(Internal::Source(_))));
        if source {
            let search = self.pages().source.search().clone();
            match step {
                None => search.open(None),
                Some(true) => search.act(Action::Step(Step::Next)),
                Some(false) => search.act(Action::Step(Step::Previous)),
            }
            return;
        }
        match step {
            None => self.open_find(),
            Some(forward) => self.find_again(forward),
        }
    }

    pub(crate) fn open_find(&mut self) {
        if let Some(tab) = self.findable() {
            self.finding(tab, |find| find.open(None));
        }
    }

    pub(crate) fn find_again(&mut self, forward: bool) {
        let Some(tab) = self.findable() else {
            return;
        };
        let open = self
            .browser()
            .page_services()
            .requests()
            .get(tab)
            .is_some_and(|tab_entry| tab_entry.find.is_open());
        match open {
            true => self.find_step(tab, forward),
            false => self.open_find(),
        }
    }

    pub(crate) fn find_typed(&mut self, tab: TabId) {
        self.finding(tab, Find::typed);
    }

    pub(crate) fn find_step(&mut self, tab: TabId, forward: bool) {
        self.finding(tab, |find| find.step(forward));
    }

    pub(crate) fn toggle_matching_case(&mut self, tab: TabId) {
        let preferences = self.browser().preferences();
        preferences.set_find_matches_case(!preferences.find_matches_case());
        self.finding(tab, Find::requery);
    }

    pub(crate) fn close_find(&mut self, tab: TabId) {
        self.finding(tab, Find::close);
    }
}
