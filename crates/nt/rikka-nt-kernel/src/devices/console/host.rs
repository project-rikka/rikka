use std::os::fd::{AsFd, OwnedFd};
use std::path::PathBuf;
use std::sync::Arc;

use rikka_nt_abi::layout::parameters;
use rikka_nt_abi::{Handle, NtStatus};
use rikka_nt_shared::Descriptor;
use rustix::termios::OptionalActions;

use super::{Console, Server};
use crate::cpu::User;
use crate::debugging::Debugged;
use crate::files::File;
use crate::io::Progress;
use crate::objects::{HandleTable, Object};
use crate::parameters::Parameters;
use crate::process::{Birth, Process};
use crate::services::{image_path, start_process};
use crate::session::Session;

const FILE_ALL_ACCESS: u32 = 0x1f_01ff;

#[derive(Debug)]
pub(crate) struct Terminal {
    screen: Arc<Object>,
    signals: Arc<Object>,
}

impl Terminal {
    pub(crate) fn objects(&self) -> [&Arc<Object>; 2] {
        [&self.screen, &self.signals]
    }

    pub(crate) fn new(screen: OwnedFd, signals: OwnedFd) -> Self {
        let file = |file| {
            let file = File::new(Descriptor::new(file), PathBuf::new(), FILE_ALL_ACCESS, 0);
            Arc::new(Object::File(file))
        };
        Self {
            screen: file(screen),
            signals: file(signals),
        }
    }

    fn prepare(&self) -> Result<(u16, u16), NtStatus> {
        const USUAL: (u16, u16) = (80, 25);
        let screen = self.screen.expect::<File>()?.disk()?;
        let mut modes = rustix::termios::tcgetattr(screen).map_err(crate::files::refused)?;
        modes.make_raw();
        rustix::termios::tcsetattr(screen, OptionalActions::Drain, &modes)
            .map_err(crate::files::refused)?;
        let size = rustix::termios::tcgetwinsize(screen.as_fd()).map_err(crate::files::refused)?;
        Ok(match (size.ws_col, size.ws_row) {
            (0, _) | (_, 0) => USUAL,
            size => size,
        })
    }
}

pub(super) fn launch(console: &Arc<Console>, at: User<u8>) -> Result<Progress, NtStatus> {
    let mut parameters = Parameters::read(at)?;
    let creator = Process::current_shared();
    let handles = HandleTable::default();
    let server = File::on_device(Server::open(console.clone()), FILE_ALL_ACCESS, 0);
    let give = |object: Arc<Object>| handles.insert(object, FILE_ALL_ACCESS, false);
    let server = give(Arc::new(Object::File(server))).0;
    let image = parameters.image_path();
    let line = match &creator.terminal {
        Some(terminal) => {
            let (columns, rows) = terminal.prepare()?;
            let screen = give(terminal.screen.clone());
            let signals = give(terminal.signals.clone()).0;
            parameters.set_streams([screen; 3]);
            format!(
                "\"{image}\" --headless --width {columns} --height {rows} \
                 --signal {signals:#x} --server {server:#x}"
            )
        }
        None => {
            parameters.set_streams([Handle::default(); 3]);
            format!("{image} {server:#x} -ForceV1")
        }
    };
    parameters.set_text(parameters::COMMAND_LINE, &line);
    let program = Session::current()
        .images
        .open(&image_path(&image)?)
        .map_err(|_| NtStatus::OBJECT_NAME_NOT_FOUND)?;
    start_process(Birth {
        program,
        parameters,
        handles,
        parent: creator.id(),
        origin: Some(Process::current().origin),
        protection: None,
        token: creator.token(),
        jobs: Vec::new(),
        debugged: Debugged::default(),
        terminal: None,
        is_suspended: false,
        is_servant: false,
        routine: None,
        answer: None,
    })?;
    Ok(Progress::done(Vec::new()))
}
