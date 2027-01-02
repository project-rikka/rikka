use std::io;
use std::os::unix::net::UnixStream;

use rikka_nt_shared::{Host, Private, Server};

use crate::inbox_apps;
use crate::logon::{known_account, set_up};
use crate::process::KernelRoutine;
use crate::session::{self, Place, Session, Standing};
use crate::subsystem::Subsystem;
use crate::volume::Volume;
use crate::{Error, Result};

struct Founding {
    process: u32,
    is_over: bool,
}

impl Host for Founding {
    fn connected(&mut self, _server: &mut Server, _stream: UnixStream) {}

    fn left(&mut self, _server: &mut Server, process: u32, raw: i32) {
        session::bury(process, raw);
        self.is_over |= process == self.process;
        if self.is_over {
            session::end_system();
        }
    }

    fn stays(&self) -> bool {
        false
    }
}

fn found(
    place: &Place,
    subsystem: Option<Box<dyn Subsystem>>,
    standing: Standing,
    routine: KernelRoutine,
) -> Result<()> {
    Session::start(place, subsystem)?;
    let mut server = Server::new()?;
    let _private = Private::enter();
    let process = session::start_helper(&mut server, standing, routine)?;
    let mut founding = Founding {
        process,
        is_over: false,
    };
    server.serve(None, &mut founding)?;
    Ok(())
}

fn found_apart(
    place: &Place,
    subsystem: &impl Fn() -> Option<Box<dyn Subsystem>>,
    standing: Standing,
    routine: KernelRoutine,
) -> Result<()> {
    match unsafe { libc::fork() } {
        -1 => return Err(io::Error::last_os_error().into()),
        0 => {
            let founded = found(place, subsystem(), standing, routine);
            if let Err(error) = &founded {
                tracing::error!("failed to set up: {error}");
            }
            unsafe { libc::_exit(founded.is_err().into()) }
        }
        process => {
            let mut status = 0;
            unsafe { libc::waitpid(process, &raw mut status, 0) };
        }
    }
    Ok(())
}

pub(crate) fn prepare(
    place: &Place,
    subsystem: impl Fn() -> Option<Box<dyn Subsystem>>,
) -> Result<Option<Box<dyn Subsystem>>> {
    let volume = Volume::layered(place.root.clone(), place.base.clone());
    if known_account(&volume).is_none() {
        found_apart(place, &subsystem, Standing::System, set_up)?;
        if known_account(&volume).is_none() {
            return Err(Error::Refused("the person could not log on".to_owned()));
        }
    }
    if !inbox_apps::are_laid_out(&volume) {
        found_apart(place, &subsystem, Standing::Servant, inbox_apps::lay_out)?;
    }
    Ok(subsystem())
}
