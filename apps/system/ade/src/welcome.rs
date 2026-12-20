use std::path::PathBuf;

use rikka_app::prelude::*;
use rikka_widgets::column;

use crate::frame;
use crate::labels;
use crate::notice::notice;
use crate::workbench::{FrameId, Workbench};

const TILE: f32 = 84.0;
const GLYPH: f32 = 30.0;
const PROJECTS: f32 = 380.0;
const PROJECTS_KEY: &str = "ade-welcome-projects";
const SIGNED_OUT: &str = "ade-welcome-signed-out";

pub(crate) fn view(workbench: &Workbench, frame: FrameId) -> impl View {
    container(
        column! {
            head(workbench, frame);
            if !workbench.shelf().is_empty() {
                motion::unfold(PROJECTS_KEY, projects(workbench, frame));
            }
        }
        .gap(Space::ROOMY)
        .align_items(Align::Center)
        .max_height(Length::FILL),
    )
    .center()
    .fill()
    .padding(Space::WIDE)
}

fn head(workbench: &Workbench, frame: FrameId) -> impl View {
    column! {
        tile(frame);
        text(tr!("ade.welcome.hint")).label().muted();
        if workbench.setup().llm.selected_account().is_none() {
            motion::unfold(
                SIGNED_OUT,
                notice(MaterialSymbol::KEY, tr!("ade.welcome.signed-out"), palette().warning)
                    .on_dismiss(tr!("ade.welcome.sign-in"), frame::sign_in(frame)),
            );
        }
    }
    .gap(Space::ROOMY)
    .align_items(Align::Center)
    .shrink(0.0)
}

fn tile(frame: FrameId) -> impl View {
    column! {
        button(icon(MaterialSymbol::FOLDER_OPEN).extent(Length::px(GLYPH)))
            .icon_only()
            .on_press(move || frame::choose_folder(frame))
            .width(TILE)
            .height(TILE);
        text(tr!("ade.welcome.open")).label().medium();
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
}

fn projects(workbench: &Workbench, frame: FrameId) -> impl View {
    let shelf = workbench.shelf();
    let opening: Vec<PathBuf> = shelf.to_vec();
    let rows = list(shelf.iter().map(|project| {
        list_item(labels::file_name(project))
            .keyed(project)
            .secondary(project.display().to_string())
            .icon(MaterialSymbol::FOLDER)
    }))
    .selected(None)
    .activates_on_press(true)
    .on_activate(
        move |workbench: &mut Workbench, index: usize| match opening.get(index) {
            Some(root) => {
                workbench.show(frame, root.clone());
            }
            None => frame::choose_folder(frame),
        },
    )
    .fill_width();
    column! {
        text(tr!("ade.welcome.projects")).caption().medium();
        rows;
    }
    .gap(Space::SNUG)
    .width(PROJECTS)
}
