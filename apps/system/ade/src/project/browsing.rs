use ade_browser::{Browser, ShownDialog, ShownTab, Steering};
use ade_turns::{Touch, Turns};
use rikka_app::prelude::*;
use rikka_web::web_view;
use rikka_widgets::{column, row};

use crate::project::act::act;
use crate::project::panel::{Closable, closable, tool, tool_when};
use crate::project::state::Project;

const DIALOG: &str = "ade-browser-dialog";
const TABS: &str = "ade-browser-tabs";

#[derive(Debug, Default)]
pub(crate) struct Browsing {
    tabs: Vec<ShownTab>,
    address: TextDocument,
    addressed: Option<(u64, String)>,
}

impl Browsing {
    pub(crate) fn is_shown(&self) -> bool {
        !self.tabs.is_empty()
    }

    pub(crate) fn shows(&self, tabs: &[ShownTab]) -> bool {
        self.tabs == tabs
    }

    pub(crate) fn follow(&mut self, tabs: Vec<ShownTab>) -> bool {
        let opened = tabs
            .iter()
            .any(|tab| !self.tabs.iter().any(|known| known.id == tab.id));
        self.tabs = tabs;
        let place = self.active().map(|tab| (tab.id, tab.uri.clone()));
        if place != self.addressed {
            let uri = place.as_ref().map_or("", |(_, uri)| uri.as_str());
            self.address.reset(uri);
            self.addressed = place;
        }
        opened
    }

    fn active(&self) -> Option<&ShownTab> {
        self.tabs.iter().find(|tab| tab.active)
    }
}

fn touch(event: &Event) -> Option<Touch> {
    match event {
        Event::PointerPressed { button, .. } => Some(Touch::Pressed(*button)),
        Event::PointerReleased { button, .. } => Some(Touch::Released(*button)),
        Event::PointerCancelled => Some(Touch::LetGo),
        Event::Scroll { .. } | Event::KeyPressed { .. } | Event::Commit(_) => Some(Touch::Used),
        _ => None,
    }
}

pub(super) fn view(browsing: &Browsing, turns: &Turns) -> Element {
    let Some(tab) = browsing.active() else {
        return Element::empty();
    };
    let turns = turns.clone();
    column! {
        if browsing.tabs.len() > 1 {
            motion::unfold(TABS, strip(&browsing.tabs));
        }
        bar(tab, &browsing.address);
        if let Some(dialog) = &tab.dialog {
            motion::unfold(DIALOG, asked(tab.id, dialog));
        }
        container(
            web_view(&tab.session)
                .observe_input(move |event| {
                    if let Some(touch) = touch(event) {
                        turns.person(touch);
                    }
                })
                .fill(),
        )
            .grow(1.0)
            .fill_width()
            .any()
            .keyed(tab.id);
    }
    .grow(1.0)
    .fill_width()
    .any()
}

fn strip(tabs: &[ShownTab]) -> Element {
    let shown: Vec<Element> = tabs
        .iter()
        .map(|tab| {
            let id = tab.id;
            let title = match tab.title.is_empty() {
                true => &tab.uri,
                false => &tab.title,
            };
            closable(
                Closable {
                    symbol: None,
                    title: Label::from(title.clone()),
                    closing: tr!("ade.panel.close", app = title),
                    shown: tab.active,
                },
                move |project| project.browse(move |browser| browser.select(id)),
                move |project| project.browse(move |browser| browser.close(id)),
            )
            .keyed(id)
            .transition(fade())
        })
        .collect();
    row! {
        for tab in shown {
            tab;
        }
    }
    .gap(Space::HAIR)
    .padding(Inset::xy(6.0, 0.0))
    .clipped()
    .fill_width()
    .any()
}

fn bar(tab: &ShownTab, address: &TextDocument) -> impl View {
    let id = tab.id;
    let steer = move |steering: Steering| {
        move |project: &mut Project| project.browse(move |browser| browser.steer(id, steering))
    };
    let (symbol, label, steering) = match tab.loading {
        true => (
            MaterialSymbol::CLOSE,
            tr!("ade.browser.stop"),
            Steering::Stop,
        ),
        false => (
            MaterialSymbol::REFRESH,
            tr!("ade.browser.reload"),
            Steering::Reload,
        ),
    };
    row! {
        tool_when(tab.can_go_back, MaterialSymbol::ARROW_BACK, tr!("ade.browser.back"), steer(Steering::Back));
        tool_when(tab.can_go_forward, MaterialSymbol::ARROW_FORWARD, tr!("ade.browser.forward"), steer(Steering::Forward));
        tool(symbol, label, steer(steering));
        text_field(address)
            .placeholder(tr!("ade.browser.address"))
            .control_size(ControlSize::Small)
            .on_submit(act(move |project| project.visit(id)))
            .grow(1.0);
    }
    .gap(Space::HAIR)
    .align_items(Align::Center)
    .padding(Inset::edges(0.0, 6.0, 6.0, 6.0))
    .fill_width()
}

fn asked(id: u64, dialog: &ShownDialog) -> Element {
    let answer = move |accept: bool| {
        act(move |project| project.browse(move |browser| browser.answer_dialog(id, accept)))
    };
    container(
        row! {
            text(dialog.message.clone()).caption().grow(1.0);
            if dialog.asks {
                button(tr!("ade.browser.decline")).secondary().small().on_press(answer(false));
            }
            button(tr!("ade.browser.accept")).small().on_press(answer(true));
        }
        .gap(Space::SNUG)
        .align_items(Align::Center),
    )
    .padding(Space::SNUG)
    .fill_width()
    .any()
}

impl Project {
    fn browse(&mut self, work: impl FnOnce(&Browser) + Send + 'static) {
        self.with_open_runner(|runner| {
            if let Some(browser) = runner.browser().cloned() {
                spawn_blocking(move || work(&browser), |(): ()| skip_view());
            }
        });
    }

    fn visit(&mut self, id: u64) {
        let typed = self
            .runner()
            .map(|runner| runner.browsing().address.text())
            .unwrap_or_default();
        self.browse(move |browser| browser.visit(id, &typed));
    }
}
