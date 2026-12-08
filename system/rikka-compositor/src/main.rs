use std::process::ExitCode;

use rikka_activation::Inherited;
use rikka_compositor::{Extent, Launch, Logging, Result};

struct Options {
    desktop: bool,
    headless: Option<Extent>,
    session_bus: Option<String>,
    socket: Option<String>,
}

enum Screens {
    Kms,
    Nested,
    Headless(Extent),
}

enum Refused {
    Unknown(String),
    SessionBusWithoutHeadless,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refused::Unknown(argument) => write!(formatter, "unknown option: {argument}"),
            Refused::SessionBusWithoutHeadless => {
                formatter.write_str("--session-bus needs --headless")
            }
        }
    }
}

const USAGE: &str = "\
Usage: rikka-compositor [OPTIONS]

The Rikka Wayland compositor.

Options:
  --no-shell        Do not start the desktop shell (rikka-shell); start it later
                    with `rikka desktop start`
  --headless[=WxH]  Run without a display (default 1280x800)
  --session-bus <ADDRESS>
                    With --headless, join the D-Bus session bus at ADDRESS
                    instead of starting a private one
  --socket <NAME>   Wayland socket name
  -h, --help        Print this help

Sockets handed over by socket activation (LISTEN_FDS) and named wayland, x11
or seam are served instead of binding new ones.

Without --headless the backend follows the environment: nested in an existing
Wayland session, or DRM/KMS on a TTY.

A TTY session starts locked and shows nothing until unlocked (disable with
rikka.lock/at-login; never with --no-shell). It follows loginctl
lock-session and unlock-session.

A nested session runs the full desktop in a window on its own D-Bus session
bus, which reaches the user's keyring. It reads the user's settings, but
changes stay in memory until it exits.
While the window has focus, every key, including Super, goes to the nested
session.

A headless session renders offscreen on its own D-Bus session bus, which
reaches the user's keyring, or on the one --session-bus names. Its output is
reachable only through ext-image-copy-capture-v1. It shows only the wallpaper
and notifications, has no workspaces and keeps every window floating.
";

const HEADLESS: Extent = Extent {
    width: 1280,
    height: 800,
};

fn main() -> ExitCode {
    rikka_heap::return_large_glibc_blocks();
    let handed = Inherited::take();
    let options = match parse() {
        Ok(Some(options)) => options,
        Ok(None) => {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(refused) => {
            eprint!("{USAGE}");
            eprintln!("{refused}");
            return ExitCode::FAILURE;
        }
    };

    let screens = match options.headless {
        Some(extent) => Screens::Headless(extent),
        None if nested() => Screens::Nested,
        None => Screens::Kms,
    };
    let launch = match screens {
        Screens::Headless(extent) => match options.session_bus {
            Some(address) => Launch::headless(extent).session_bus(address),
            None => Launch::headless(extent).private_bus(),
        },
        Screens::Nested => Launch::nested(),
        Screens::Kms => Launch::kms().locked(options.desktop),
    };
    let launch = launch.desktop(options.desktop).inherit(handed);
    let launch = match options.socket {
        Some(name) => launch.socket(name),
        None => launch,
    };
    let logging = rikka_compositor::install_logging(launch.journal());
    match screens {
        Screens::Headless(_) => tracing::info!("no host display; running headless"),
        Screens::Nested => tracing::info!("host display found; running nested"),
        Screens::Kms => {}
    }

    unsafe { rikka_gpu_drivers::narrow_system() };

    match run(launch, &logging) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run(launch: Launch, logging: &Logging) -> Result<()> {
    let mut compositor = launch.start()?;
    if let Some(path) = logging.name_after(compositor.socket_name()) {
        tracing::info!("logging to {}", path.display());
    }
    compositor.run()
}

fn nested() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var_os("WAYLAND_SOCKET").is_some()
}

fn parse() -> Result<Option<Options>, Refused> {
    let mut options = Options {
        desktop: true,
        headless: None,
        session_bus: None,
        socket: None,
    };
    let mut arguments = std::env::args().skip(1);

    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--no-shell" => options.desktop = false,
            "--headless" => options.headless = Some(HEADLESS),
            "--session-bus" => match arguments.next() {
                Some(address) => options.session_bus = Some(address),
                None => return Err(Refused::Unknown("--session-bus <ADDRESS>".to_owned())),
            },
            "--socket" => match arguments.next() {
                Some(name) => options.socket = Some(name),
                None => return Err(Refused::Unknown("--socket <NAME>".to_owned())),
            },
            "-h" | "--help" => return Ok(None),
            _ => match named(&argument) {
                Some(("--headless", size)) => options.headless = Some(extent(size)?),
                Some(("--session-bus", address)) => options.session_bus = Some(address.to_owned()),
                Some(("--socket", name)) => options.socket = Some(name.to_owned()),
                _ => return Err(Refused::Unknown(argument)),
            },
        }
    }
    if options.session_bus.is_some() && options.headless.is_none() {
        return Err(Refused::SessionBusWithoutHeadless);
    }
    Ok(Some(options))
}

fn named(argument: &str) -> Option<(&str, &str)> {
    let (name, value) = argument.split_once('=')?;
    name.starts_with("--").then_some((name, value))
}

fn extent(size: &str) -> Result<Extent, Refused> {
    let refuse = || Refused::Unknown(format!("--headless={size}"));
    let (width, height) = size.split_once(['x', 'X']).ok_or_else(refuse)?;
    Ok(Extent {
        width: width.trim().parse().map_err(|_| refuse())?,
        height: height.trim().parse().map_err(|_| refuse())?,
    })
}
