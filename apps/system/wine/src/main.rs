mod bottle;
mod format;
mod library;
mod load;
mod opening;
mod run;
mod runners;
mod services;
mod sidebar;
mod system;
mod widgets;
mod wine;

use std::process::ExitCode;

use rikka_app::prelude::*;

use crate::wine::Wine;

const RUN: &str = "run";

rikka_app::global_allocator!();

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    if words.first().map(String::as_str) == Some(RUN) {
        return run::main(&words[1..]);
    }
    let launched = LaunchRequest::from_arguments(std::env::args_os());
    let result = App::new("rikka-wine")
        .i18n(rikka_i18n::embedded!())
        .instance(Instance::single())
        .window(window(launched))
        .run();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("rikka-wine: {error}");
            ExitCode::FAILURE
        }
    }
}

fn window(launched: LaunchRequest) -> Window<Wine> {
    Window::new(Wine::new, wine::view)
        .title(tr!("wine.title"))
        .size(1240.0, 820.0)
        .min_size(900.0, 600.0)
        .on_start(move |wine: &mut Wine| {
            wine.start();
            wine.opened_with(launched.clone());
        })
        .on_open(Wine::opened_with)
}
