#![cfg_attr(windows, windows_subsystem = "windows")]

mod adjust;
mod assistant;
mod atelier;
mod caption;
mod command;
mod easel;
mod editing;
mod filing;
mod gizmo;
mod modeler;
mod orbit;
mod painting;
mod panel;
mod rail;
mod scene;
mod sheet;
mod tip;
mod tool;
mod uv;
mod view;
mod workspace;

use std::path::PathBuf;

use rikka_app::Sender;
use rikka_app::prelude::*;

use crate::modeler::Modeler;

const SIZE: (f32, f32) = (1320.0, 860.0);
const SMALLEST: (f32, f32) = (640.0, 420.0);

rikka_app::global_allocator!();

fn main() -> rikka_app::Result<()> {
    rikka_log::keep_beside_program();
    if rikka_assist::launched_for_tools() {
        return assistant::serve_launch();
    }
    App::new("rikka-modeler")
        .draws_3d()
        .computes_in_background()
        .i18n(rikka_i18n::embedded!().embedded(rikka_assist_connect::CATALOGS))
        .windows(|open: LaunchRequest| -> Vec<Window<Modeler>> {
            match open.paths() {
                paths if paths.is_empty() => vec![window(None)],
                paths => paths.into_iter().map(|path| window(Some(path))).collect(),
            }
        })
        .run()
}

fn window(path: Option<PathBuf>) -> Window<Modeler> {
    Window::new(
        move |sender: Sender<Modeler>| Modeler::new(sender, path),
        view::view,
    )
    .title_from(caption::title)
    .size(SIZE.0, SIZE.1)
    .min_size(SMALLEST.0, SMALLEST.1)
    .caption(caption::bar)
    .on_focus(Modeler::focused)
    .on_close_request(Modeler::ask_to_close)
}
