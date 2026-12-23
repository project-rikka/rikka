mod frame;
mod hint;
mod labels;
mod notice;
mod project;
mod roster;
mod screen;
mod settings;
mod setup;
mod trust;
mod vigil;
mod welcome;
mod workbench;

use rikka_app::prelude::*;
use rikka_ui_video::VideoStore;

use crate::frame::Doors;
use crate::workbench::Workbench;

rikka_app::global_allocator!();

fn main() -> rikka_app::Result<()> {
    let doors = Doors::default();
    let workbench = Shared::new(Workbench::load(doors.clone()));
    let ran = App::new("rikka-ade")
        .prefers_3d()
        .plays_video(VideoStore::default())
        .i18n(
            rikka_i18n::embedded!()
                .embedded(ade_chat::CATALOGS)
                .embedded(rikka_file_view::CATALOGS)
                .embedded(rikka_llm_accounts::CATALOGS)
                .embedded(rikka_llm_settings::CATALOGS)
                .embedded(rikka_usage_bar::CATALOGS),
        )
        .on_activate(move |request: LaunchRequest| doors.arrive(&workbench, request))
        .run();
    rikka_web::wait_for_closed_runtimes();
    ran
}
