mod listed;

use std::io::{self, IsTerminal as _, Write};
use std::os::unix::process::CommandExt as _;
use std::path::PathBuf;
use std::process::Command;

use cli_command::WindowsCommand;
use futures_util::StreamExt as _;
use rikka_format::format_bytes;
use rikka_notify::{Icon, Notification, Notifications, Urgency};
use rikka_nt_launch::{Component, Invocation, Launcher, Preparation};
use rikka_nt_provision::{Failure, Provision, Step};

use self::listed::{Standing, components, processes, programs, software};
use crate::error::{Error, Result};
use crate::printer::Printer;

const RUNTIME: &str = "rikka-nt";
const DESKTOP_ENTRY: &str = "rikka-windows";

pub(super) fn run(command: WindowsCommand, printer: Printer) -> Result<()> {
    let launcher = Launcher::new()?;
    let home = launcher.home();
    match command {
        WindowsCommand::Prepare { language } => prepare(&launcher, language),
        WindowsCommand::Status => printer.report(&Standing::of(&home.read()?)),
        WindowsCommand::Programs => printer.report(&programs(home.read()?.config.programs)),
        WindowsCommand::Run { invocation } => {
            let result = supervise(&launcher, &invocation);
            if let Err(error) = &result
                && !matches!(error, Error::ProgramFailed(_))
                && !io::stderr().is_terminal()
            {
                notify(&error.to_string());
            }
            result
        }
        WindowsCommand::Open { address } => open(&launcher, &address),
        WindowsCommand::Exec { program } => {
            let error = Command::new(rikka_open::companion(RUNTIME))
                .args(program)
                .exec();
            Err(Error::Runtime(error))
        }
        WindowsCommand::Processes => printer.report(&processes(launcher.processes())),
        WindowsCommand::Stop => {
            launcher.stop();
            Ok(())
        }
        WindowsCommand::Software => {
            let registry = home.read()?.registry()?;
            printer.report(&software(registry.software()))
        }
        WindowsCommand::Remove { id } => {
            let mut software = home.read()?.registry()?.software().into_iter();
            let found = software.find(|known| known.id == id);
            let found = found.ok_or(Error::NoSuchSoftware(id))?;
            finished(&launcher, &Invocation::Command(found.uninstaller))
        }
        WindowsCommand::Components => {
            let installation = home.read()?;
            let software = installation.registry()?.software();
            printer.report(&components(&installation.drive(), &software))
        }
        WindowsCommand::Add { component } => {
            let found = Component::named(&component).ok_or(Error::NoSuchComponent(component))?;
            finished(&launcher, &Invocation::Component(found))
        }
        WindowsCommand::Folder => say(&home.read()?.drive_folder().to_string_lossy()),
        WindowsCommand::Reset => {
            launcher.reset()?;
            Ok(())
        }
    }
}

fn open(launcher: &Launcher, address: &str) -> Result<()> {
    if let Err(error) = launcher.refresh() {
        eprintln!("the desktop does not know which addresses programs open: {error}");
    }
    Ok(rikka_open::open_link(address)?)
}

fn say(text: &str) -> Result<()> {
    writeln!(io::stdout().lock(), "{text}")?;
    Ok(())
}

fn supervise(launcher: &Launcher, words: &[String]) -> Result<()> {
    let invocation = match Invocation::parse(words).ok_or(Error::UnknownProgram)? {
        Invocation::File { path, arguments } => Invocation::File {
            path: located(launcher, path)?,
            arguments,
        },
        invocation => invocation,
    };
    finished(launcher, &invocation)
}

fn located(launcher: &Launcher, path: PathBuf) -> Result<PathBuf> {
    if !path.exists()
        && let Some(named) = path.to_str()
        && let Some(found) = launcher.home().read()?.drive().host_path(named)
    {
        return Ok(found);
    }
    Ok(std::path::absolute(path)?)
}

fn finished(launcher: &Launcher, invocation: &Invocation) -> Result<()> {
    match launcher.run(invocation)?.code {
        Some(0) | None => Ok(()),
        Some(code) => Err(Error::ProgramFailed(code)),
    }
}

fn notify(message: &str) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    let Ok(runtime) = runtime else {
        return;
    };
    let notification = Notification::new("Windows")
        .body(message)
        .icon(Icon::named(DESKTOP_ENTRY))
        .desktop_entry(DESKTOP_ENTRY)
        .urgency(Urgency::Normal);
    if let Err(error) = runtime.block_on(Notifications::new().notify(&notification)) {
        eprintln!("cannot show a notification: {error}");
    }
}

fn prepare(launcher: &Launcher, language: Option<String>) -> Result<()> {
    let installation = launcher.home().read()?;
    if installation.base.is_none() {
        let language = language.or_else(session_language).unwrap_or_default();
        download(launcher, &language)?;
    } else if let Some(incomplete) = launcher.home().incomplete_base()?
        && let Err(error) = download(launcher, &incomplete.manifest.language)
    {
        eprintln!("cannot add newer parts of Windows: {error}");
    }
    let shows_progress = io::stderr().is_terminal();
    launcher.prepare(|step| {
        if shows_progress && let Preparation::Runtimes { done, total } = step {
            eprint!("\rInstalling runtimes: {} / {total}   ", done + 1);
        }
    })?;
    if shows_progress {
        eprintln!();
    }
    Ok(())
}

fn session_language() -> Option<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .find_map(|name| std::env::var(name).ok().filter(|tag| !tag.is_empty()))
}

fn download(launcher: &Launcher, language: &str) -> Result<()> {
    let provision = Provision::start(language, launcher.home().own_bases());
    let shows_progress = io::stderr().is_terminal();
    let mut updates = Box::pin(provision.updates());
    while let Some(step) = rikka_worker::block_on(updates.next()) {
        match step {
            Step::Running(progress) => {
                if shows_progress && let Some(fraction) = progress.fraction() {
                    let (done, total) = (format_bytes(progress.done), format_bytes(progress.total));
                    eprint!("\r{:3.0}%  {done} / {total}   ", fraction * 100.0);
                }
            }
            Step::Done => {
                if shows_progress {
                    eprintln!();
                }
                return Ok(());
            }
            Step::Failed(failure) => return Err(Error::Provision(failure)),
        }
    }
    Err(Error::Provision(Failure::Cancelled))
}
