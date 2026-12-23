#![cfg_attr(windows, windows_subsystem = "windows")]

mod animator;
mod arrival;
mod assistant;
mod bar;
mod caption;
mod command;
mod dialogs;
mod dock;
mod mmd;
mod opening;
mod output;
mod view;
mod wording;

use animator_preferences::Preferences;
use rikka_app::prelude::*;

use crate::animator::Animator;

const SIZE: (f32, f32) = (1360.0, 900.0);
const SMALLEST: (f32, f32) = (760.0, 560.0);
const SPIRV_VALIDATION: (&str, &str) = ("SLANG_RUN_SPIRV_VALIDATION", "1");

rikka_app::global_allocator!();

fn main() -> rikka_app::Result<()> {
    rikka_log::keep_beside_program();
    if rikka_assist::launched_for_tools() {
        return assistant::serve_launch();
    }
    unsafe { std::env::set_var(SPIRV_VALIDATION.0, SPIRV_VALIDATION.1) };
    App::new("rikka-animator")
        .draws_3d()
        .computes_in_background()
        .i18n(
            rikka_i18n::embedded!()
                .embedded(rikka_timeline::CATALOGS)
                .embedded(animator_ui::CATALOGS)
                .embedded(animator_timeline::CATALOGS)
                .embedded(animator_viewport::CATALOGS)
                .embedded(animator_inspector::CATALOGS)
                .embedded(animator_mmd_layout::CATALOGS)
                .embedded(animator_shader_editor::CATALOGS)
                .embedded(animator_effects::CATALOGS)
                .embedded(animator_sound_editor::CATALOGS)
                .embedded(animator_library_browser::CATALOGS)
                .embedded(animator_export::CATALOGS)
                .embedded(animator_transport::CATALOGS)
                .embedded(rikka_assist_connect::CATALOGS),
        )
        .windows(windows)
        .run()
}

fn windows(open: LaunchRequest) -> Vec<Window<Animator>> {
    let opening = open.paths();
    vec![
        Window::new(
            move |sender: Sender<Animator>| Animator::new(opening, Preferences::open(), sender),
            view::view,
        )
        .title(tr!("animator.title"))
        .title_from(caption::window_title)
        .size(SIZE.0, SIZE.1)
        .min_size(SMALLEST.0, SMALLEST.1)
        .caption(caption::bar)
        .on_start(|animator: &mut Animator| animator.start())
        .on_focus(|animator: &mut Animator| animator.focused())
        .on_close_request(Animator::ask_to_close),
    ]
}
