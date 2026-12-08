use std::path::PathBuf;
use std::process::ExitCode;

use rikka_keyring::{Binding, Daemon};
use rikka_secrets_relay::SecretsRelay;
use rustix::process::{DumpableBehavior, Resource, Rlimit, set_dumpable_behavior, setrlimit};

const KEYRINGS: &str = "keyrings";

const RELAY_ARGUMENT: &str = "--relay";

const STARTER_ADDRESS_ENV: &str = "DBUS_STARTER_ADDRESS";

const USAGE: &str = "\
Usage: rikka-keyring [--relay <ADDRESS>]

Serves the Secret Service (org.freedesktop.secrets) on the session bus.

Options:
  --relay <ADDRESS>  Relay the keyring on the bus at ADDRESS to the bus that
                     activated this process, admitting only the Secret Service
                     interfaces; ends when either bus goes away
  -h, --help         Print this help
";

enum Mode {
    Serve,
    Relay(String),
}

#[derive(Debug, thiserror::Error)]
enum Error {
    #[error("failed to keep keyring memory out of reach: {0}")]
    Harden(std::io::Error),
    #[error("no data folder: {0}")]
    Dirs(#[from] rikka_dirs::Error),
    #[error(transparent)]
    Keyring(#[from] rikka_keyring::Error),
    #[error("a relay runs only when a bus activates it ({STARTER_ADDRESS_ENV} is not set)")]
    NotActivated,
    #[error("failed to reach a bus: {0}")]
    Bus(#[from] zbus::Error),
    #[error("failed to relay the keyring: {0}")]
    Relay(#[from] rikka_secrets_relay::Error),
}

fn main() -> ExitCode {
    let mode = match parse(std::env::args().skip(1)) {
        Ok(Some(mode)) => mode,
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
    rikka_log::install("info");
    let ran = harden().and_then(|()| match mode {
        Mode::Serve => serve(),
        Mode::Relay(keyring) => relay(&keyring),
    });
    match ran {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn parse(mut arguments: impl Iterator<Item = String>) -> Result<Option<Mode>, String> {
    let Some(first) = arguments.next() else {
        return Ok(Some(Mode::Serve));
    };
    let mode = match first.as_str() {
        "-h" | "--help" => return Ok(None),
        RELAY_ARGUMENT => match arguments.next() {
            Some(address) => Mode::Relay(address),
            None => return Err(format!("{RELAY_ARGUMENT} needs an address")),
        },
        _ => return Err(format!("unknown argument: {first}")),
    };
    match arguments.next() {
        Some(extra) => Err(format!("unexpected argument: {extra}")),
        None => Ok(Some(mode)),
    }
}

fn serve() -> Result<(), Error> {
    let folder = folder()?;
    zbus::block_on(async {
        let _served = Daemon::new(folder)
            .binding(Binding::SystemdCredentials)
            .serve()
            .await?;
        std::future::pending::<()>().await;
        Ok(())
    })
}

fn relay(keyring: &str) -> Result<(), Error> {
    let starter = std::env::var(STARTER_ADDRESS_ENV).map_err(|_| Error::NotActivated)?;
    zbus::block_on(async {
        let keyring = zbus::connection::Builder::address(keyring)?.build().await?;
        let relayed = zbus::connection::Builder::address(starter.as_str())?
            .build()
            .await?;
        let mut relay = SecretsRelay::start(keyring, relayed).await?;
        tracing::info!("relaying the keyring");
        relay.closed().await;
        tracing::info!("a relayed bus went away; the relay ends");
        Ok(())
    })
}

fn harden() -> Result<(), Error> {
    set_dumpable_behavior(DumpableBehavior::NotDumpable)
        .map_err(|error| Error::Harden(error.into()))?;
    setrlimit(
        Resource::Core,
        Rlimit {
            current: Some(0),
            maximum: Some(0),
        },
    )
    .map_err(|error| Error::Harden(error.into()))
}

fn folder() -> Result<PathBuf, Error> {
    Ok(rikka_dirs::Paths::resolve()?.data_dir().join(KEYRINGS))
}
