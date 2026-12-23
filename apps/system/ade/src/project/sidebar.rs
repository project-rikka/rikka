use ade_thread::{Summary, Unseen};
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::frame;
use crate::project::act::{given, with_setup};
use crate::project::state::Project;
use crate::project::tab::Tab;
use crate::project::{explorer, git, shelf};
use crate::workbench::{FrameId, Workbench};

const WIDTH: f32 = 268.0;
const GLYPH: f32 = 18.0;
const TOGGLE: f32 = 17.0;
const SIDEBAR: &str = "ade-sidebar";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Standing {
    #[default]
    Settled,
    Commands,
    Finished,
    Failed,
    Working,
    Asking,
}

impl From<Option<Unseen>> for Standing {
    fn from(unseen: Option<Unseen>) -> Standing {
        match unseen {
            None => Standing::Settled,
            Some(Unseen::Finished) => Standing::Finished,
            Some(Unseen::Failed) => Standing::Failed,
        }
    }
}

pub(super) struct Line<'a> {
    pub(super) thread: &'a Summary,
    pub(super) standing: Standing,
}

pub(super) fn beside(workbench: &Workbench, frame: &FrameId) -> Element {
    if !workbench.shows_sidebar() {
        return Element::empty();
    }
    row! {
        component_with(|project: &Project| project, *frame, view);
        rule_upright();
    }
    .fill_height()
    .any()
    .keyed(SIDEBAR)
    .transition(motion::drift(Edge::Leading))
}

pub(crate) fn toggle(workbench: &Workbench) -> impl View {
    let (symbol, label) = match workbench.shows_sidebar() {
        true => (MaterialSymbol::LEFT_PANEL_CLOSE, tr!("ade.sidebar.hide")),
        false => (MaterialSymbol::LEFT_PANEL_OPEN, tr!("ade.sidebar.show")),
    };
    button(icon(symbol).extent(Length::px(TOGGLE)))
        .icon_only()
        .ghost()
        .small()
        .on_press(|workbench: &mut Workbench| workbench.toggle_sidebar())
        .tooltip(label)
}

fn view(project: &Project, frame: &FrameId) -> impl View {
    let tab = project.tab();
    let body = match tab {
        Tab::Threads => component_with(|workbench: &Workbench| workbench, *frame, threads_pane),
        Tab::Files => component(|project: &Project| project, files_pane),
        Tab::Git => component(|project: &Project| project, git_pane),
    };
    container(
        column! {
            segmented(tab.at())
                .segments(Tab::ALL.map(Tab::label))
                .glyphs(Tab::ALL.map(Tab::glyph))
                .on_select(given(|project, index: usize| {
                    project.turn_to(Tab::ALL[index.min(Tab::ALL.len() - 1)]);
                }))
                .fill_width();
            page_stack(tab.at(), body).grow(1.0).fill_width();
        }
        .gap(Space::SNUG)
        .padding(Inset::xy(10.0, 12.0))
        .fill_width()
        .fill_height(),
    )
    .width(WIDTH)
    .fill_height()
}

fn threads_pane(workbench: &Workbench, frame: &FrameId) -> Element {
    let Some(project) = workbench.here() else {
        return Element::empty();
    };
    let _minute = project.minute();
    column! {
        row! {
            new();
            add_project(*frame);
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .fill_width();
        shelf::view(workbench, project, *frame);
    }
    .gap(Space::SNUG)
    .grow(1.0)
    .fill_width()
    .any()
}

fn files_pane(project: &Project) -> Element {
    explorer::view(project.shown(), &project.places().files)
}

fn git_pane(project: &Project) -> impl View {
    let _minute = project.minute();
    git::sidebar(project.shown().git(), project.places())
}

fn new() -> impl View {
    button(
        row! {
            icon(MaterialSymbol::ADD).extent(Length::px(GLYPH));
            text(tr!("ade.sidebar.new"));
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center),
    )
    .secondary()
    .small()
    .on_press(with_setup(|project, setup| project.begin(setup)))
    .grow(1.0)
}

fn add_project(frame: FrameId) -> impl View {
    button(icon(MaterialSymbol::CREATE_NEW_FOLDER).extent(Length::px(GLYPH)))
        .icon_only()
        .secondary()
        .small()
        .on_press(move || frame::choose_folder(frame))
        .tooltip(tr!("ade.shelf.add"))
}
