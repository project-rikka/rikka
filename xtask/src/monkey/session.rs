use std::collections::BTreeSet;
use std::fs::File;
use std::os::fd::AsFd as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use rikka_activation::{Handover, Role, WaylandSocket};
use rikka_worker::wait_readable;
use rustix::process::{Pid, PidfdFlags, Signal, kill_process, pidfd_open};

use super::Play;
use super::input::{Extent, Hands};
use super::sandbox::{self, DOCUMENTS, LOGS_ENV, TREE_ENV};
use crate::host;

const SOCKET: &str = "monkey";

const SCREEN: Extent = Extent {
    width: 1280,
    height: 800,
};

const LEAVING_PATIENCE: Duration = Duration::from_secs(5);

const TOLD: usize = 12;

const TROUBLE: [&str; 4] = ["ERROR", "panicked at", "SIGSEGV", "stale"];

enum End {
    Left,
    Outlasted,
    Broke(String),
}

pub(crate) fn session(program: Option<&str>, play: &Play) -> Result<()> {
    let tree = PathBuf::from(std::env::var_os(TREE_ENV).context("run `cargo xtask monkey`")?);
    let logs = PathBuf::from(std::env::var_os(LOGS_ENV).context("run `cargo xtask monkey`")?);
    let deadline = Instant::now() + Duration::from_secs(play.seconds);
    let first = play.seed();
    let mut broken = 0;
    let mut round = 0;
    while Instant::now() < deadline {
        let seed = first.wrapping_add(round);
        round += 1;
        let log = logs.join(format!("{seed}.log"));
        let left = deadline.saturating_duration_since(Instant::now());
        match play_round(&tree, program, seed, deadline, &log)? {
            End::Left => println!("seed {seed}: left by itself"),
            End::Outlasted => println!("seed {seed}: still running after {}s", left.as_secs()),
            End::Broke(how) => {
                broken += 1;
                println!("seed {seed}: BROKE ({how}); log in {}", log.display());
            }
        }
        for line in trouble(&host::read_lossy(&log)?) {
            println!("    {line}");
        }
    }
    if broken > 0 {
        bail!("{broken} of {round} rounds broke");
    }
    Ok(())
}

fn play_round(
    tree: &Path,
    program: Option<&str>,
    seed: u32,
    deadline: Instant,
    log: &Path,
) -> Result<End> {
    let socket = WaylandSocket::bind(SOCKET)?;
    let mut command = Command::new(sandbox::compositor(tree));
    command.arg(format!("--headless={}x{}", SCREEN.width, SCREEN.height));
    match program {
        Some(program) => command
            .args(["--no-shell", "--", program])
            .args(documents()?),
        None => command.args(["--profile", "full"]),
    };
    let output =
        File::create(log).with_context(|| format!("failed to create {}", log.display()))?;
    command
        .current_dir(home()?)
        .stdout(output.try_clone()?)
        .stderr(output);
    let mut compositor = Handover::new()
        .socket(Role::Wayland, socket.listener().as_fd())?
        .spawn(command)
        .context("failed to start the compositor")?;

    let refused = match Hands::connect(socket.path(), SCREEN, seed) {
        Ok(mut hands) => play_until(&mut hands, &mut compositor, deadline)?,
        Err(error) => Some(error),
    };
    if (refused.is_some() && exits_within(&compositor, LEAVING_PATIENCE)?)
        || compositor.try_wait()?.is_some()
    {
        return Ok(ended(compositor.wait()?));
    }
    kill_process(Pid::from_child(&compositor), Signal::TERM)?;
    let status = compositor.wait()?;
    Ok(match refused {
        Some(error) => End::Broke(format!("no more input: {error}")),
        None if status.success() => End::Outlasted,
        None => End::Broke(format!("ended with {status} when told to stop")),
    })
}

fn play_until(
    hands: &mut Hands,
    compositor: &mut Child,
    deadline: Instant,
) -> Result<Option<rikka_virtual_input::Error>> {
    while Instant::now() < deadline && compositor.try_wait()?.is_none() {
        match hands.act() {
            Ok(pause) => std::thread::sleep(pause),
            Err(error) => return Ok(Some(error)),
        }
    }
    Ok(None)
}

fn exits_within(child: &Child, patience: Duration) -> Result<bool> {
    let process = pidfd_open(Pid::from_child(child), PidfdFlags::empty())?;
    let deadline = Instant::now() + patience;
    Ok(wait_readable(process.as_fd(), Some(deadline))?)
}

fn ended(status: ExitStatus) -> End {
    match status.success() {
        true => End::Left,
        false => End::Broke(format!("ended with {status}")),
    }
}

fn documents() -> Result<Vec<PathBuf>> {
    let shown = Path::new(DOCUMENTS);
    if !shown.is_dir() {
        return Ok(Vec::new());
    }
    let home = home()?;
    host::entries(shown)?
        .into_iter()
        .map(|document| {
            let name = document.file_name().context("every entry has a name")?;
            let copy = home.join(name);
            host::copy(&document, &copy)?;
            host::set_mode(&copy, 0o644)?;
            Ok(copy)
        })
        .collect()
}

fn home() -> Result<PathBuf> {
    std::env::home_dir().context("the sandbox has no home")
}

fn trouble(log: &str) -> Vec<&str> {
    let mut seen = BTreeSet::new();
    log.lines()
        .filter(|line| TROUBLE.iter().any(|sign| line.contains(sign)))
        .filter(|line| seen.insert(line.split_once(' ').map_or(*line, |(_, told)| told)))
        .take(TOLD)
        .collect()
}
