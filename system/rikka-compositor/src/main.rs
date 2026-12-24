use std::ffi::OsString;
use std::process::ExitCode;

use rikka_activation::Inherited;
use rikka_compositor::{Compositor, Error, Extent, Launch, Logging, Result};
use rikka_compositor_reactor::Interest;
use rikka_session::profile::Profile;

struct Options {
    desktop: bool,
    headless: Option<Extent>,
    session_bus: Option<String>,
    socket: Option<String>,
    profile: Option<Profile>,
    program: Vec<OsString>,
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
Usage: rikka-compositor [OPTIONS] [-- PROGRAM [ARGUMENTS]...]

The Rikka Wayland compositor.

Options:
  --no-shell        Do not start the desktop shell (rikka-shell); start it later
                    with `rikka desktop start`
  --headless[=WxH]  Run without a display (default 1280x800)
  --session-bus <ADDRESS>
                    With --headless, join the D-Bus session bus at ADDRESS
                    instead of starting a private one
  --socket <NAME>   Wayland socket name
  --profile <NAME>  full (the desktop) or simple (the wallpaper and one
                    workspace of floating windows, with no lock screen);
                    headless sessions are simple, others full
  -h, --help        Print this help

A PROGRAM after `--` runs inside the session, which ends when it exits and
fails when it fails; `--profile simple -- PROGRAM` makes a kiosk.

Sockets handed over by socket activation (LISTEN_FDS) and named wayland, x11
or seam are served instead of binding new ones.

Without --headless the backend follows the environment: nested in an existing
Wayland session, or DRM/KMS on a TTY.

A full TTY session starts locked and shows nothing until unlocked (disable with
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
    let kiosk = options.profile == Some(Profile::Simple);
    let launch = match screens {
        Screens::Headless(extent) => match options.session_bus {
            Some(address) => Launch::headless(extent).session_bus(address),
            None => Launch::headless(extent).private_bus(),
        },
        Screens::Nested => Launch::nested(),
        Screens::Kms => Launch::kms().locked(options.desktop && !kiosk),
    };
    let launch = match options.profile {
        Some(profile) => launch.profile(profile),
        None => launch,
    };
    let launch = launch
        .desktop(options.desktop)
        .program(options.program)
        .inherit(handed);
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

    if let Err(error) = rikka_open_files::raise_limit() {
        tracing::warn!("cannot raise the limit of open files: {error}");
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
    let termination = rikka_worker::termination().map_err(Error::EventLoop)?;
    compositor
        .reactor()
        .watch(
            termination,
            Interest::READABLE,
            |compositor: &mut Compositor, _| {
                tracing::info!("asked to end");
                compositor.stop();
            },
        )
        .map_err(Error::EventLoop)?;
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
        profile: None,
        program: Vec::new(),
    };
    let mut arguments = std::env::args_os().skip(1);

    while let Some(argument) = arguments.next() {
        let Some(text) = argument.to_str() else {
            return Err(Refused::Unknown(argument.to_string_lossy().into_owned()));
        };
        match text {
            "--" => {
                options.program = arguments.collect();
                break;
            }
            "--no-shell" => options.desktop = false,
            "--headless" => options.headless = Some(HEADLESS),
            "--session-bus" => match arguments
                .next()
                .and_then(|address| address.into_string().ok())
            {
                Some(address) => options.session_bus = Some(address),
                None => return Err(Refused::Unknown("--session-bus <ADDRESS>".to_owned())),
            },
            "--socket" => match arguments.next().and_then(|name| name.into_string().ok()) {
                Some(name) => options.socket = Some(name),
                None => return Err(Refused::Unknown("--socket <NAME>".to_owned())),
            },
            "--profile" => {
                let name = arguments.next().and_then(|name| name.into_string().ok());
                options.profile = Some(profile(name.as_deref().unwrap_or_default())?);
            }
            "-h" | "--help" => return Ok(None),
            _ => match named(text) {
                Some(("--headless", size)) => options.headless = Some(extent(size)?),
                Some(("--session-bus", address)) => options.session_bus = Some(address.to_owned()),
                Some(("--socket", name)) => options.socket = Some(name.to_owned()),
                Some(("--profile", name)) => options.profile = Some(profile(name)?),
                _ => return Err(Refused::Unknown(text.to_owned())),
            },
        }
    }
    if options.session_bus.is_some() && options.headless.is_none() {
        return Err(Refused::SessionBusWithoutHeadless);
    }
    Ok(Some(options))
}

fn profile(name: &str) -> Result<Profile, Refused> {
    Profile::from_name(name).ok_or_else(|| Refused::Unknown(format!("--profile={name}")))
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
