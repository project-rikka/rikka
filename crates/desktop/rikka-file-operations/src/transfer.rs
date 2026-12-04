use std::cell::RefCell;
use std::io::{ErrorKind, Read, Write};
use std::ops::ControlFlow;

use crate::address::Address;
use crate::error::Error;
use crate::store::Landed;

pub(crate) const CHUNK: usize = 128 * 1024;

thread_local! {
    static BUFFER: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

#[derive(Debug)]
pub(crate) enum Stop {
    Read(std::io::Error),
    Write(std::io::Error),
    Cancelled,
}

impl Stop {
    pub(crate) fn located<L: Address>(self, source: &L, destination: &L) -> Error<L> {
        match self {
            Stop::Read(error) => Error::from_io(&error, source),
            Stop::Write(error) => Error::from_io(&error, destination),
            Stop::Cancelled => Error::Cancelled,
        }
    }
}

pub(crate) fn pump<R: Read + ?Sized, W: Write + ?Sized>(
    source: &mut R,
    sink: &mut W,
    landed: &mut Landed<'_>,
) -> Result<(), Stop> {
    BUFFER.with_borrow_mut(|buffer| {
        buffer.resize(CHUNK, 0);
        let mut fresh = 0;
        loop {
            if landed(fresh).is_break() {
                return Err(Stop::Cancelled);
            }
            let read = match source.read(buffer) {
                Ok(0) => return Ok(()),
                Ok(read) => read,
                Err(error) if error.kind() == ErrorKind::Interrupted => {
                    fresh = 0;
                    continue;
                }
                Err(error) => return Err(Stop::Read(error)),
            };
            sink.write_all(&buffer[..read]).map_err(Stop::Write)?;
            fresh = read as u64;
        }
    })
}

pub(crate) fn report(landed: &mut Landed<'_>, bytes: u64) -> Result<(), Stop> {
    match landed(bytes) {
        ControlFlow::Continue(()) => Ok(()),
        ControlFlow::Break(()) => Err(Stop::Cancelled),
    }
}
