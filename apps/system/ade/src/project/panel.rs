use ade_computer::Status;
use ade_stage::{Handover, OpenedApp, Stage};
use rikka_app::prelude::*;
use rikka_embed::embed_view;
use rikka_widgets::{Ratio, column, row, split};

use crate::notice::notice;
use crate::project::act::{act, given};
use crate::project::browsing;
use crate::project::machine;
use crate::project::runner::Runner;
use crate::project::state::Project;

const FIRST_SHARE: f32 = 0.5;
const LEAST_WORK: f32 = 360.0;
const STRIP: f32 = 38.0;
const TAB: f32 = 28.0;
const WIDEST_TITLE: f32 = 160.0;
const GLYPH: f32 = 14.0;
const TOOL: f32 = 16.0;
const SPINNER: f32 = 18.0;
const PANEL: &str = "ade-panel";
const WORK: &str = "ade-work";
const HELD_BACK: &str = "ade-held-back";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Exhibit {
    Computer,
    Browser,
    App(u64),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Extent {
    #[default]
    Beside,
    Whole,
    Folded,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum HeldBack {
    Unsaved,
    Failed(String),
}

#[derive(Debug, Default)]
pub(crate) struct Panel {
    extent: Extent,
    chosen: Option<Exhibit>,
    held_back: Option<(u64, HeldBack)>,
}

impl Panel {
    pub(crate) fn arrived(&mut self, exhibit: Exhibit) {
        self.chosen = Some(exhibit);
        if self.extent == Extent::Folded {
            self.extent = Extent::Beside;
        }
    }

    fn choose(&mut self, exhibit: Exhibit) {
        self.chosen = Some(exhibit);
        self.held_back = None;
    }

    pub(crate) fn is_folded(&self) -> bool {
        self.extent == Extent::Folded
    }

    fn is_whole(&self) -> bool {
        self.extent == Extent::Whole
    }

    fn fold(&mut self, folded: bool) {
        self.extent = match folded {
            true => Extent::Folded,
            false => Extent::Beside,
        };
    }

    fn widen(&mut self, whole: bool) {
        self.extent = match whole {
            true => Extent::Whole,
            false => Extent::Beside,
        };
    }

    fn shown(&self, exhibits: &[Exhibit]) -> Option<Exhibit> {
        self.chosen
            .filter(|chosen| exhibits.contains(chosen))
            .or_else(|| exhibits.last().copied())
    }
}

pub(crate) fn share() -> Ratio {
    Ratio::new(FIRST_SHARE)
}

fn exhibits(runner: &Runner) -> Vec<Exhibit> {
    runner
        .apps()
        .iter()
        .map(|app| Exhibit::App(app.id))
        .chain(runner.browsing().is_shown().then_some(Exhibit::Browser))
        .chain(runner.machine().is_shown().then_some(Exhibit::Computer))
        .collect()
}

fn showing(project: &Project) -> bool {
    !project.panel().is_folded()
        && project
            .runner()
            .is_some_and(|runner| !exhibits(runner).is_empty())
}

pub(super) fn beside(project: &Project, work: impl View) -> Element {
    let shown = showing(project);
    if shown && project.panel().is_whole() {
        return panel().grow(1.0).fill_height().any();
    }
    let share = project.panel_share().clone();
    split(
        Axis::Horizontal,
        &share,
        work.any().keyed(WORK),
        match shown {
            true => panel().fill().any(),
            false => Element::empty(),
        },
    )
    .min_first(LEAST_WORK)
    .fold_second(!shown)
    .on_resize(move |ratio: f32| {
        share.set(ratio);
        skip_view();
    })
    .grow(1.0)
    .fill_height()
    .any()
}

fn panel() -> Element {
    component(|project: &Project| project, view)
        .build()
        .keyed(PANEL)
        .transition(motion::drift(Edge::Trailing))
}

pub(crate) fn toggle() -> Element {
    component(
        |project: &Project| project,
        |project: &Project| {
            let present = project
                .runner()
                .is_some_and(|runner| !exhibits(runner).is_empty());
            if !present {
                return Element::empty();
            }
            let folded = project.panel().is_folded();
            let (symbol, label) = match folded {
                true => (MaterialSymbol::RIGHT_PANEL_OPEN, tr!("ade.panel.show")),
                false => (MaterialSymbol::RIGHT_PANEL_CLOSE, tr!("ade.panel.hide")),
            };
            tool(symbol, label, move |project| {
                project.arrange_panel(|panel| panel.fold(!folded));
            })
        },
    )
}

fn view(project: &Project) -> Element {
    let Some(runner) = project.runner() else {
        return Element::empty();
    };
    let exhibits = exhibits(runner);
    let Some(shown) = project.panel().shown(&exhibits) else {
        return Element::empty();
    };
    let tabs: Vec<Element> = exhibits
        .iter()
        .filter_map(|exhibit| tab(runner, *exhibit, *exhibit == shown))
        .collect();
    let held_back = held_back(project.panel(), runner, shown);
    let whole = project.panel().is_whole();
    let (symbol, label) = match whole {
        true => (MaterialSymbol::CLOSE_FULLSCREEN, tr!("ade.panel.narrow")),
        false => (MaterialSymbol::OPEN_IN_FULL, tr!("ade.panel.widen")),
    };
    column! {
        row! {
            row! {
                for tab in tabs {
                    tab;
                }
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center)
            .clipped()
            .grow(1.0);
            outside(shown);
            tool(symbol, label, move |project| {
                project.arrange_panel(|panel| panel.widen(!whole));
            });
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .padding(Inset::xy(6.0, 0.0))
        .height(STRIP)
        .fill_width();
        if let Some(held) = held_back {
            held;
        }
        body(runner, shown).keyed(shown);
    }
    .fill()
    .any()
}

fn outside(shown: Exhibit) -> Option<Element> {
    let label = match shown {
        Exhibit::Computer => return None,
        Exhibit::Browser => tr!("ade.browser.outside"),
        Exhibit::App(_) => tr!("ade.panel.outside"),
    };
    Some(
        tool(MaterialSymbol::OPEN_IN_NEW, label, move |project| {
            project.open_outside(shown);
        })
        .keyed(MaterialSymbol::OPEN_IN_NEW)
        .transition(fade()),
    )
}

fn held_back(panel: &Panel, runner: &Runner, shown: Exhibit) -> Option<Element> {
    let (id, reason) = panel.held_back.as_ref()?;
    let app = runner
        .apps()
        .iter()
        .find(|app| app.id == *id && shown == Exhibit::App(*id))?;
    let (message, color) = match reason {
        HeldBack::Unsaved => (tr!("ade.panel.unsaved", app = &app.title), palette().accent),
        HeldBack::Failed(reason) => (Label::from(reason.clone()), palette().danger),
    };
    Some(motion::unfold(
        (HELD_BACK, reason),
        container(notice(MaterialSymbol::INFO, message, color))
            .padding(Inset::xy(8.0, 0.0))
            .fill_width(),
    ))
}

fn body(runner: &Runner, shown: Exhibit) -> Element {
    match shown {
        Exhibit::Computer => machine::view(runner.machine()),
        Exhibit::Browser => runner.browser().map_or_else(Element::empty, |browser| {
            browsing::view(runner.browsing(), browser.turns())
        }),
        Exhibit::App(id) => match runner.apps().iter().find(|app| app.id == id) {
            Some(app) if app.embed.windows().is_empty() => opening(app),
            Some(app) => embed_view(&app.embed).grow(1.0).fill_width().any(),
            None => Element::empty(),
        },
    }
}

fn opening(app: &OpenedApp) -> Element {
    container(
        column! {
            spinner().extent(Length::px(SPINNER));
            text(tr!("ade.panel.opening", app = &app.title)).caption().muted();
        }
        .gap(Space::SNUG)
        .align_items(Align::Center),
    )
    .center()
    .grow(1.0)
    .fill_width()
    .any()
}

fn tab(runner: &Runner, exhibit: Exhibit, shown: bool) -> Option<Element> {
    let (symbol, title) = match exhibit {
        Exhibit::Computer => (MaterialSymbol::COMPUTER, tr!("ade.machine.screen")),
        Exhibit::Browser => (MaterialSymbol::PUBLIC, tr!("ade.browser.title")),
        Exhibit::App(id) => {
            let app = runner.apps().iter().find(|app| app.id == id)?;
            (MaterialSymbol::WIDGETS, Label::from(app.title.clone()))
        }
    };
    let closing = match exhibit {
        Exhibit::Computer => tr!("ade.machine.close"),
        Exhibit::Browser | Exhibit::App(_) => tr!("ade.panel.close", app = &title.to_string()),
    };
    Some(
        closable(
            Closable {
                symbol: Some(symbol),
                title,
                closing,
                shown,
            },
            move |project| project.arrange_panel(|panel| panel.choose(exhibit)),
            move |project| project.close_exhibit(exhibit),
        )
        .keyed(exhibit)
        .transition(fade()),
    )
}

pub(crate) struct Closable {
    pub(crate) symbol: Option<MaterialSymbol>,
    pub(crate) title: Label,
    pub(crate) closing: Label,
    pub(crate) shown: bool,
}

pub(crate) fn closable(
    tab: Closable,
    choose: impl Fn(&mut Project) + 'static,
    close: impl Fn(&mut Project) + 'static,
) -> Element {
    let Closable {
        symbol,
        title,
        closing,
        shown,
    } = tab;
    let palette = palette();
    let (ink, background) = match shown {
        true => (palette.text, palette.surface),
        false => (palette.text_muted, Color::TRANSPARENT),
    };
    container(
        row! {
            button(
                row! {
                    symbol.map(|symbol| icon(symbol).extent(Length::px(GLYPH)).color(ink));
                    text(title).label().color(ink).no_wrap().max_width(WIDEST_TITLE);
                }
                .gap(Space::SNUG)
                .align_items(Align::Center),
            )
            .ghost()
            .small()
            .on_press(act(choose));
            tool(MaterialSymbol::CLOSE, closing, close);
        }
        .align_items(Align::Center),
    )
    .background(background)
    .radius(Corner::Item)
    .height(TAB)
    .any()
}

pub(crate) fn tool(
    symbol: MaterialSymbol,
    label: Label,
    press: impl Fn(&mut Project) + 'static,
) -> Element {
    tool_when(true, symbol, label, press)
}

pub(crate) fn tool_when(
    enabled: bool,
    symbol: MaterialSymbol,
    label: Label,
    press: impl Fn(&mut Project) + 'static,
) -> Element {
    button(icon(symbol).extent(Length::px(TOOL)))
        .icon_only()
        .ghost()
        .small()
        .enabled(enabled)
        .on_press(act(press))
        .tooltip(label)
}

impl Project {
    pub(crate) fn arrange_panel(&mut self, arrange: impl FnOnce(&mut Panel)) {
        motion::reshape();
        arrange(self.panel_mut());
    }

    fn close_exhibit(&mut self, exhibit: Exhibit) {
        self.with_open_runner(|runner| match exhibit {
            Exhibit::Computer => runner.close_machine(),
            Exhibit::Browser => runner.close_browser(),
            Exhibit::App(id) => runner.close_app(id),
        });
    }

    fn open_outside(&mut self, exhibit: Exhibit) {
        let Some(stage) = self.runner().and_then(Runner::stage).cloned() else {
            return;
        };
        match exhibit {
            Exhibit::Computer => {}
            Exhibit::Browser => open_page(&stage),
            Exhibit::App(id) => {
                self.arrange_panel(|panel| panel.held_back = None);
                spawn(
                    async move {
                        let token = tokio::task::spawn_blocking(rikka_app::activation_token);
                        let token = token.await.ok().flatten();
                        stage.apps().open_outside(id, token).await
                    },
                    given(move |project, opened: Result<Handover, String>| {
                        project.opened_outside(id, opened);
                    }),
                );
            }
        }
    }

    fn opened_outside(&mut self, id: u64, opened: Result<Handover, String>) {
        let reason = match opened {
            Ok(Handover::Opened) => return skip_view(),
            Ok(Handover::Unsaved) => HeldBack::Unsaved,
            Err(reason) => HeldBack::Failed(reason),
        };
        self.arrange_panel(|panel| panel.held_back = Some((id, reason)));
    }

    pub(super) fn staged(&mut self, thread: &str) {
        let mut arrived = None;
        self.with_runner(thread, |runner| arrived = runner.staged());
        if let Some(exhibit) = arrived {
            self.exhibit(thread, exhibit);
        }
    }

    pub(super) fn browsed(&mut self, thread: &str) {
        let mut opened = false;
        self.with_runner(thread, |runner| opened = runner.browsed());
        if opened {
            self.exhibit(thread, Exhibit::Browser);
        }
    }

    pub(super) fn machine_stands(&mut self, thread: &str, standing: Status) {
        let mut arrived = false;
        self.with_runner(thread, |runner| arrived = runner.machine_stands(standing));
        if arrived {
            self.exhibit(thread, Exhibit::Computer);
        }
    }

    fn exhibit(&mut self, thread: &str, exhibit: Exhibit) {
        if self.open_thread() == thread {
            self.arrange_panel(|panel| panel.arrived(exhibit));
        }
    }
}

fn open_page(stage: &Stage) {
    let tabs = stage.browser().tabs();
    let Some(page) = tabs.into_iter().find(|tab| tab.active) else {
        return;
    };
    spawn_blocking(
        move || {
            if let Err(error) = rikka_open::open_link(&page.uri) {
                tracing::warn!(%error, "failed to open the page outside");
            }
        },
        |(): ()| skip_view(),
    );
}
