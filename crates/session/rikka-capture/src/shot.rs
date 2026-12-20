use std::time::Instant;

use crate::capture::{CONSTRAINT_RETRIES, Frame, Session};
use crate::error::{Error, Result};
use crate::screen::{NEGOTIATION_TIMEOUT, Screen};
use crate::source::{Region, Source};

#[derive(Clone, Copy, Debug, Default)]
pub struct ShotOptions {
    pub cursor: bool,
    pub region: Option<Region>,
}

impl ShotOptions {
    pub fn cursor(mut self, include: bool) -> Self {
        self.cursor = include;
        self
    }

    pub fn region(mut self, region: Region) -> Self {
        self.region = Some(region);
        self
    }
}

#[derive(Clone)]
pub struct Shot {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl Shot {
    pub fn take(source: &Source, options: ShotOptions) -> Result<Self> {
        Self::take_with(&mut Screen::connect()?, source, options)
    }

    pub fn take_with(screen: &mut Screen, source: &Source, options: ShotOptions) -> Result<Self> {
        Self::take_all(screen, [(source, options)])
            .pop()
            .unwrap_or(Err(Error::Failed("capture completed without a frame")))
    }

    pub fn take_all<'a>(
        screen: &mut Screen,
        requests: impl IntoIterator<Item = (&'a Source, ShotOptions)>,
    ) -> Vec<Result<Self>> {
        let mut takings: Vec<Taking> = requests
            .into_iter()
            .map(|(source, options)| Taking::open(screen, source, options))
            .collect();
        let deadline = Instant::now() + NEGOTIATION_TIMEOUT;
        while takings.iter().any(Taking::is_negotiating) {
            match screen.dispatch(Some(deadline)) {
                Ok(true) => {}
                Ok(false) => break,
                Err(error) => return failed_all(takings, &error),
            }
        }
        takings = takings
            .into_iter()
            .map(|taking| taking.negotiated(screen))
            .collect();
        while takings.iter().any(Taking::is_capturing) {
            match screen.dispatch(None) {
                Ok(true) => {}
                Ok(false) => {
                    return failed_all(takings, &Error::Failed("capture connection closed"));
                }
                Err(error) => return failed_all(takings, &error),
            }
            takings = takings
                .into_iter()
                .map(|taking| taking.settled(screen))
                .collect();
        }
        takings.into_iter().map(Taking::finish).collect()
    }
}

enum Taking {
    Negotiating {
        session: Session,
        region: Option<Region>,
    },
    Capturing {
        session: Session,
        attempts: usize,
    },
    Done(Result<Shot>),
}

impl Taking {
    fn open(screen: &mut Screen, source: &Source, options: ShotOptions) -> Taking {
        match screen.frames(source, options.cursor) {
            Ok(frames) => Taking::Negotiating {
                session: Session::new(frames),
                region: options.region,
            },
            Err(error) => Taking::Done(Err(error)),
        }
    }

    fn is_negotiating(&self) -> bool {
        match self {
            Taking::Negotiating { session, .. } => {
                session.frames().generation() == 0 && !session.frames().is_stopped()
            }
            Taking::Capturing { .. } | Taking::Done(_) => false,
        }
    }

    fn is_capturing(&self) -> bool {
        matches!(self, Taking::Capturing { .. })
    }

    fn negotiated(self, screen: &mut Screen) -> Taking {
        let Taking::Negotiating {
            mut session,
            region,
        } = self
        else {
            return self;
        };
        if session.frames().is_stopped() {
            return Taking::Done(Err(Error::Stopped));
        }
        if session.frames().generation() == 0 {
            return Taking::Done(Err(Error::Failed(
                "no buffer constraints received from capture session",
            )));
        }
        session.accept_constraints();
        if let Err(error) = session.crop(region) {
            return Taking::Done(Err(error));
        }
        Taking::request(session, screen, 0)
    }

    fn request(mut session: Session, screen: &mut Screen, attempts: usize) -> Taking {
        if attempts == CONSTRAINT_RETRIES {
            return Taking::Done(Err(Error::Failed(
                "capture session kept renegotiating buffer constraints",
            )));
        }
        match session.request(screen) {
            Ok(()) => Taking::Capturing {
                session,
                attempts: attempts + 1,
            },
            Err(error) => Taking::Done(Err(error)),
        }
    }

    fn settled(self, screen: &mut Screen) -> Taking {
        let Taking::Capturing {
            mut session,
            attempts,
        } = self
        else {
            return self;
        };
        match session.settle() {
            Ok(None) => Taking::Capturing { session, attempts },
            Ok(Some(Frame::Drawn)) => {
                let mut pixels = Vec::new();
                Taking::Done(match session.rgba_into(&mut pixels) {
                    Some((width, height)) => Ok(Shot {
                        width,
                        height,
                        pixels,
                    }),
                    None => Err(Error::Failed("capture completed without a frame")),
                })
            }
            Ok(Some(Frame::ConstraintsChanged)) => Taking::request(session, screen, attempts),
            Err(error) => Taking::Done(Err(error)),
        }
    }

    fn finish(self) -> Result<Shot> {
        match self {
            Taking::Done(shot) => shot,
            Taking::Negotiating { .. } | Taking::Capturing { .. } => {
                Err(Error::Failed("capture completed without a frame"))
            }
        }
    }
}

fn failed_all(takings: Vec<Taking>, error: &Error) -> Vec<Result<Shot>> {
    takings
        .into_iter()
        .map(|taking| match taking {
            Taking::Done(shot) => shot,
            Taking::Negotiating { .. } | Taking::Capturing { .. } => {
                Err(Error::Protocol(error.to_string()))
            }
        })
        .collect()
}

impl std::fmt::Debug for Shot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shot")
            .field("width", &self.width)
            .field("height", &self.height)
            .finish_non_exhaustive()
    }
}
