use browser_pages::Cause;
use rikka_app::prelude::*;
use rikka_widgets::column;

use crate::page::Page;
use crate::shell::Shell;
use browser_model::TabId;

const WIDEST: f32 = 560.0;
const GLYPH: f32 = 48.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Crash {
    Page,
    Engine,
}

impl Shell {
    pub(crate) fn follow_crash(&mut self, tab: TabId, crashed: bool) {
        let known = self
            .browser()
            .page_services()
            .requests()
            .get(tab)
            .is_some_and(|tab_requests| tab_requests.crash.is_some());
        match (crashed, known) {
            (true, false) => self.crashed(tab, Crash::Page),
            (false, true) => self.forget_crash(tab),
            _ => {}
        }
    }

    pub(crate) fn crashed(&mut self, tab: TabId, crash: Crash) {
        {
            let page_services = self.browser().page_services();
            let mut requests = page_services.requests_mut();
            let tab_requests = requests.edit(tab);
            tab_requests.dialogs.clear();
            tab_requests.prompts.clear();
            tab_requests.signing = None;
            tab_requests.pointing = None;
            tab_requests.crash = Some(crash);
        }
        self.page_left_fullscreen(tab);
    }

    fn forget_crash(&mut self, tab: TabId) {
        if let Some(tab_requests) = self
            .browser()
            .page_services()
            .requests_mut()
            .edit_existing(tab)
        {
            tab_requests.crash = None;
        }
    }

    fn reload_crashed(&mut self, tab: TabId) {
        self.forget_crash(tab);
        let mut model = self.browser().edit();
        let Some(tab_entry) = model.tab_mut(tab) else {
            return;
        };
        tab_entry.visit_tracker.set_cause(Cause::Reload);
        match tab_entry.page().view().cloned() {
            Some(view) if view.is_open() => view.reload(),
            Some(view) => {
                let state = view.state();
                tab_entry.set_page(match state.is_empty() {
                    true => Page::Unloaded,
                    false => Page::Discarded(state.bytes()),
                });
                drop(model);
                self.changed();
            }
            None => {}
        }
    }
}

pub(crate) fn view(crash: Crash, tab: TabId) -> Container {
    let title = match crash {
        Crash::Page => tr!("browser.crash.page"),
        Crash::Engine => tr!("browser.crash.engine"),
    };
    container(
        column! {
            icon(MaterialSymbol::ERROR).extent(Length::px(GLYPH)).color(palette().text_muted);
            text(title).title();
            button(text(tr!("browser.crash.reload")))
                .primary()
                .on_press(move |shell: &mut Shell| shell.reload_crashed(tab));
        }
        .gap(Space::NORMAL)
        .max_width(WIDEST)
        .fill_width(),
    )
    .center()
    .padding(Inset::all(Space::WIDE))
    .background(palette().background)
    .on_press(skip_view)
    .focusless()
}
