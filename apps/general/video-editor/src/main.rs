#![cfg_attr(windows, windows_subsystem = "windows")]

mod art;
mod assistant;
mod attributes;
mod caption;
mod command;
mod controls;
mod easing;
mod editor;
mod export;
mod gallery;
mod live;
mod media_previews;
mod monitor;
mod panel;
mod playback;
mod probe;
mod quality;
mod reformat;
mod relink;
mod stage;
mod status;
mod timeline;
mod tool;
mod transport;
mod trimmer;
mod view;
mod window;
mod wording;

use rikka_app::prelude::*;

rikka_app::global_allocator!();

fn main() -> rikka_app::Result<()> {
    rikka_log::keep_beside_program();
    if rikka_assist::launched_for_tools() {
        return assistant::serve_launch();
    }
    App::new("rikka-video-editor")
        .decodes_video()
        .computes()
        .i18n(
            rikka_i18n::embedded!()
                .embedded(rikka_effects::CATALOGS)
                .embedded(rikka_figure_editing::CATALOGS)
                .embedded(rikka_timeline::CATALOGS)
                .embedded(rikka_assist_connect::CATALOGS),
        )
        .windows(|open: LaunchRequest| window::opening(open.paths()))
        .run()
}
