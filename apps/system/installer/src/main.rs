mod art;
mod forms;
mod installer;
mod keyboard;
mod link;
mod partitions;
mod progress;
mod restoring;
mod view;
mod wording;

use std::process::ExitCode;
use std::sync::Arc;

use installer_sys::{DemoHost, DryRunHost, Host, Mode, RemoteHost, SERVE_FLAG, SystemHost};
use rikka_app::prelude::*;

use crate::installer::Installer;

rikka_app::global_allocator!();

const NAME: &str = "rikka-installer";

const USAGE: &str = "\
usage: rikka-installer [--demo | --dry-run]

Installs RikkaOS from its live medium: UEFI, GPT, systemd-boot and an
/etc/nixos written as a flake.

  --demo       run against a made-up machine; no root, no disk touched
  --dry-run    probe this machine, but run nothing that writes
  -h, --help   this help
";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let mode = match arguments.as_slice() {
        [] => Mode::Live,
        [flag] if flag == "--demo" => Mode::Demo,
        [flag] if flag == "--dry-run" => Mode::DryRun,
        [flag] if flag == SERVE_FLAG => return serve(),
        [flag] if flag == "-h" || flag == "--help" => {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        _ => {
            eprint!("{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    match run(mode) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{NAME}: {error}");
            ExitCode::FAILURE
        }
    }
}

fn serve() -> ExitCode {
    match installer_sys::serve(&SystemHost, std::io::stdin(), std::io::stdout()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{NAME}: helper failed: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(mode: Mode) -> rikka_app::Result<()> {
    let host = host(mode);
    App::new(NAME)
        .i18n(rikka_i18n::embedded!())
        .window(
            Window::new(move || Installer::new(host.clone(), mode), view::root)
                .title(tr!("installer.title"))
                .size(1280.0, 800.0)
                .min_size(900.0, 640.0)
                .maximized(true)
                .transparent(true)
                .title_bar(|_| false)
                .theme(|_| Some(Theme::light().glass()))
                .on_start(Installer::start)
                .on_shape(Installer::reshaped)
                .on_close_request(Installer::close_requested),
        )
        .run()
}

fn host(mode: Mode) -> Result<Arc<dyn Host>, String> {
    match mode {
        Mode::Demo => Ok(Arc::new(DemoHost::paced())),
        Mode::DryRun => Ok(Arc::new(DryRunHost::default())),
        Mode::Live => {
            let program = std::env::current_exe()
                .map_err(|error| format!("cannot find this program: {error}"))?;
            RemoteHost::elevated(&program.to_string_lossy())
                .map(|host| Arc::new(host) as Arc<dyn Host>)
                .map_err(|error| error.to_string())
        }
    }
}
