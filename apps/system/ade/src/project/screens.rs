use ade_chat::Screen;
use ade_computer::Status;
use ade_stage::{Handover, OpenedApp, Stage};
use rikka_app::prelude::*;
use rikka_embed::embed_view;
use rikka_widgets::{column, row};

use crate::notice::notice;
use crate::project::act::{act, given};
use crate::project::browsing;
use crate::project::machine;
use crate::project::runner::Runner;
use crate::project::state::Project;

pub(crate) const CANVAS: (u32, u32) = (1280, 720);
const PROPORTION: f32 = CANVAS.0 as f32 / CANVAS.1 as f32;
const STRIP: f32 = 38.0;
const TAB: f32 = 28.0;
const WIDEST_TITLE: f32 = 160.0;
const GLYPH: f32 = 14.0;
const TOOL: f32 = 16.0;
const SPINNER: f32 = 18.0;
const BODY: &str = "ade-screens-body";
const HELD_BACK: &str = "ade-screens-held-back";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Exhibit {
    Computer,
    Browser,
    App(u64),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Extent {
    #[default]
    Docked,
    Folded,
    Whole,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum HeldBack {
    Unsaved,
    Failed(String),
}

#[derive(Debug, Default)]
pub(crate) struct Screens {
    extent: Extent,
    chosen: Option<Exhibit>,
    held_back: Option<(u64, HeldBack)>,
}

impl Screens {
    fn arrived(&mut self, exhibit: Exhibit, is_first: bool) {
        self.chosen = Some(exhibit);
        if is_first || self.is_folded() {
            self.dock();
        }
    }

    fn choose(&mut self, exhibit: Exhibit) {
        self.chosen = Some(exhibit);
        self.held_back = None;
        if self.is_folded() {
            self.dock();
        }
    }

    fn is_folded(&self) -> bool {
        self.extent == Extent::Folded
    }

    pub(super) fn is_whole(&self) -> bool {
        self.extent == Extent::Whole
    }

    pub(super) fn dock(&mut self) {
        self.extent = Extent::Docked;
    }

    fn shown(&self, exhibits: &[Exhibit]) -> Option<Exhibit> {
        self.chosen
            .filter(|chosen| exhibits.contains(chosen))
            .or_else(|| exhibits.last().copied())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Room {
    Docked,
    Whole,
}

impl Room {
    pub(super) fn column(self, column: Flex) -> Flex {
        match self {
            Room::Docked => column.fill_width(),
            Room::Whole => column.grow(1.0).fill(),
        }
    }

    pub(super) fn frame(self, screen: impl View) -> Container {
        let frame = container(screen).fill_width();
        match self {
            Room::Docked => frame.aspect_ratio(PROPORTION).align_self(Align::Center),
            Room::Whole => frame.grow(1.0),
        }
    }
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

fn is_present(project: &Project) -> bool {
    project
        .runner()
        .is_some_and(|runner| !exhibits(runner).is_empty())
}

pub(super) fn is_whole(project: &Project) -> bool {
    project.screens().is_whole() && is_present(project)
}

pub(super) fn dock(project: &Project) -> Option<Screen> {
    is_present(project).then(|| Screen {
        view: component(|project: &Project| project, docked).build(),
        is_open: !project.screens().is_folded(),
    })
}

fn docked(project: &Project) -> Element {
    view(project, Room::Docked)
}

pub(super) fn whole(project: &Project) -> Element {
    view(project, Room::Whole)
}

fn view(project: &Project, room: Room) -> Element {
    let Some(runner) = project.runner() else {
        return Element::empty();
    };
    let exhibits = exhibits(runner);
    let screens = project.screens();
    let Some(shown) = screens.shown(&exhibits) else {
        return Element::empty();
    };
    let is_open = room == Room::Whole || !screens.is_folded();
    room.column(column! {
        header(runner, &exhibits, shown, room, is_open);
        if let Some(held) = held_back(screens, runner, shown) {
            held.shrink(0.0);
        }
        if is_open {
            body(runner, shown, room)
                .keyed((BODY, shown))
                .transition(motion::drift(Edge::Bottom));
        }
    })
    .any()
}

fn header(
    runner: &Runner,
    exhibits: &[Exhibit],
    shown: Exhibit,
    room: Room,
    is_open: bool,
) -> impl View {
    let tabs: Vec<Element> = exhibits
        .iter()
        .filter_map(|exhibit| tab(runner, *exhibit, *exhibit == shown))
        .collect();
    let (symbol, label, extent) = match room {
        Room::Docked => (
            MaterialSymbol::OPEN_IN_FULL,
            tr!("ade.screens.widen"),
            Extent::Whole,
        ),
        Room::Whole => (
            MaterialSymbol::CLOSE_FULLSCREEN,
            tr!("ade.screens.narrow"),
            Extent::Docked,
        ),
    };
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
        tool(symbol, label, move |project| project.screens_mut().extent = extent);
        if room == Room::Docked {
            fold(is_open);
        }
    }
    .gap(Space::TIGHT)
    .align_items(Align::Center)
    .padding(Inset::xy(6.0, 0.0))
    .height(STRIP)
    .shrink(0.0)
    .fill_width()
}

fn fold(is_open: bool) -> Element {
    let (label, extent) = match is_open {
        true => (tr!("ade.screens.fold"), Extent::Folded),
        false => (tr!("ade.screens.unfold"), Extent::Docked),
    };
    button(expand_chevron(is_open, TOOL, palette().text))
        .icon_only()
        .ghost()
        .small()
        .on_press(act(move |project| project.screens_mut().extent = extent))
        .tooltip(label)
}

fn outside(shown: Exhibit) -> Option<Element> {
    let label = match shown {
        Exhibit::Computer => return None,
        Exhibit::Browser => tr!("ade.browser.outside"),
        Exhibit::App(_) => tr!("ade.screens.outside"),
    };
    Some(
        tool(MaterialSymbol::OPEN_IN_NEW, label, move |project| {
            project.open_outside(shown);
        })
        .keyed(MaterialSymbol::OPEN_IN_NEW)
        .transition(fade()),
    )
}

fn held_back(screens: &Screens, runner: &Runner, shown: Exhibit) -> Option<Element> {
    let (id, reason) = screens.held_back.as_ref()?;
    let app = runner
        .apps()
        .iter()
        .find(|app| app.id == *id && shown == Exhibit::App(*id))?;
    let (message, color) = match reason {
        HeldBack::Unsaved => (
            tr!("ade.screens.unsaved", app = &app.title),
            palette().accent,
        ),
        HeldBack::Failed(reason) => (Label::from(reason.clone()), palette().danger),
    };
    Some(motion::unfold(
        (HELD_BACK, reason),
        container(notice(MaterialSymbol::INFO, message, color))
            .padding(Inset::xy(8.0, 0.0))
            .fill_width(),
    ))
}

fn body(runner: &Runner, shown: Exhibit, room: Room) -> Element {
    match shown {
        Exhibit::Computer => machine::view(runner.machine(), room),
        Exhibit::Browser => runner.browser().map_or_else(Element::empty, |browser| {
            browsing::view(runner.browsing(), browser.turns(), room)
        }),
        Exhibit::App(id) => match runner.apps().iter().find(|app| app.id == id) {
            Some(app) if app.embed.windows().is_empty() => room.frame(opening(app)).any(),
            Some(app) => room.frame(embed_view(&app.embed).fill()).any(),
            None => Element::empty(),
        },
    }
}

fn opening(app: &OpenedApp) -> Element {
    container(
        column! {
            spinner().extent(Length::px(SPINNER));
            text(tr!("ade.screens.opening", app = &app.title)).caption().muted();
        }
        .gap(Space::SNUG)
        .align_items(Align::Center),
    )
    .center()
    .fill()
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
        Exhibit::Browser | Exhibit::App(_) => tr!("ade.screens.close", app = &title.to_string()),
    };
    Some(
        closable(
            Closable {
                symbol: Some(symbol),
                title,
                closing,
                shown,
            },
            move |project| project.screens_mut().choose(exhibit),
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
                self.screens_mut().held_back = None;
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
        self.screens_mut().held_back = Some((id, reason));
    }

    pub(super) fn staged(&mut self, thread: &str) {
        self.exhibit(thread, Runner::staged);
    }

    pub(super) fn browsed(&mut self, thread: &str) {
        self.exhibit(thread, |runner| {
            runner.browsed().then_some(Exhibit::Browser)
        });
    }

    pub(super) fn machine_stands(&mut self, thread: &str, standing: Status) {
        self.exhibit(thread, |runner| {
            runner.machine_stands(standing).then_some(Exhibit::Computer)
        });
    }

    fn exhibit(&mut self, thread: &str, follow: impl FnOnce(&mut Runner) -> Option<Exhibit>) {
        let mut arrival = None;
        self.with_runner(thread, |runner| {
            let is_first = exhibits(runner).is_empty();
            arrival = follow(runner).map(|exhibit| (exhibit, is_first));
        });
        if let Some((exhibit, is_first)) = arrival
            && self.open_thread() == thread
        {
            self.screens_mut().arrived(exhibit, is_first);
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
