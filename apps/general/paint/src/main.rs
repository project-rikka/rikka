#![cfg_attr(windows, windows_subsystem = "windows")]

mod action;
mod assistant;
mod camera;
mod canvas;
mod caption;
mod checker;
mod colors;
mod command;
mod develop_menu;
mod direct;
mod figures;
mod ink;
mod new_image;
mod operation;
mod options;
mod paint;
mod panel;
mod picture;
mod pointer;
mod recent;
mod selection;
mod session;
mod start;
mod status;
mod stroke;
mod swatches;
mod tab;
mod thumbnail;
mod tool;
mod tools;
mod typing;
mod view;
mod window;
mod wording;
mod workspace;

use rikka_app::prelude::*;

const SHUTDOWN_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

rikka_app::global_allocator!();

fn main() -> rikka_app::Result<()> {
    rikka_log::keep_beside_program();
    if rikka_assist::launched_for_tools() {
        return assistant::serve_launch();
    }
    let ran = App::new("rikka-paint")
        .i18n(
            rikka_i18n::embedded!()
                .embedded(rikka_effects::CATALOGS)
                .embedded(rikka_figure_editing::CATALOGS)
                .embedded(rikka_assist_connect::CATALOGS),
        )
        .computes_in_background()
        .windows(|open: LaunchRequest| window::opening(open.paths()))
        .run();
    tab::drain(SHUTDOWN_TIMEOUT);
    ran
}
