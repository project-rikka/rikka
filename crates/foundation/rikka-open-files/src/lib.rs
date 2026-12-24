//! How many files a process may hold open.
//!
//! Sessions start programs with a low soft limit, because programs that call `select` break
//! beyond it. A program that holds buffers, fences and sockets for every window raises its own
//! limit and gives the low one back to the programs it starts.

use std::io;
use std::os::unix::process::CommandExt as _;
use std::process::Command;
use std::sync::OnceLock;

use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};

static INHERITED: OnceLock<Rlimit> = OnceLock::new();

/// Raises this process's limit to the highest the system allows it.
pub fn raise_limit() -> io::Result<()> {
    let inherited = INHERITED.get_or_init(|| getrlimit(Resource::Nofile));
    let raised = Rlimit {
        current: inherited.maximum,
        maximum: inherited.maximum,
    };
    Ok(setrlimit(Resource::Nofile, raised)?)
}

/// Starts `command` with the limit this process was started with. Does nothing in a process that
/// never raised its own.
pub fn restore_limit(command: &mut Command) -> &mut Command {
    let Some(inherited) = INHERITED.get().copied() else {
        return command;
    };
    unsafe {
        command.pre_exec(move || Ok(setrlimit(Resource::Nofile, inherited)?));
    }
    command
}
