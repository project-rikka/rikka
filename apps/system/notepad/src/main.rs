mod caption;
mod command;
mod encodings;
mod go_to;
mod note;
mod notepad;
mod recent;
mod status;
mod view;
mod watching;
mod window;

use rikka_app::prelude::*;

rikka_app::global_allocator!();

fn main() -> rikka_app::Result<()> {
    let launched = LaunchRequest::from_arguments(std::env::args_os());
    App::new("rikka-notepad")
        .instance(Instance::single())
        .i18n(rikka_i18n::embedded!())
        .window(window::opening(launched.paths()))
        .run()
}
