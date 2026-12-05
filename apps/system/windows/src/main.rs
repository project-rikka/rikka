mod adding;
mod details;
mod first_run;
mod format;
mod launching;
mod library;
mod load;
mod manager;
mod preferences;
mod prefixes;
mod progress;
mod protonfixes;
mod readiness;
mod runners;
mod services;
mod sessions;
mod settings_form;
mod sidebar;
mod tools;
mod widgets;

use rikka_app::prelude::*;

use crate::launching::Opening;
use crate::manager::Manager;

pub(crate) const PROGRAM: &str = "rikka-windows";

rikka_app::mimalloc!();

fn main() -> rikka_app::Result<()> {
    let app = App::new(PROGRAM).instance(Instance::single());
    let opening = match launching::requested_app(std::env::args_os()) {
        Some(_) if app.hand_off() => return Ok(()),
        Some(id) => {
            rikka_i18n::embedded!().build()?.install();
            match launching::launch_headless(&id) {
                Ok(()) => return Ok(()),
                Err(failure) => Opening::Failed { app: id, failure },
            }
        }
        None => Opening::Plain,
    };
    app.i18n(rikka_i18n::embedded!())
        .window(window(opening))
        .run()
}

fn window(opening: Opening) -> Window<Manager> {
    Window::new(
        move |sender: Sender<Manager>| Manager::new(sender, opening),
        manager::view,
    )
    .title(tr!("windows.title"))
    .size(1240.0, 800.0)
    .min_size(920.0, 600.0)
    .on_start(Manager::start)
    .on_open(Manager::opened)
}
