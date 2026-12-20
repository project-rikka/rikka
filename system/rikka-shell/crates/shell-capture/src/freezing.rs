use std::sync::Arc;

use rikka_seam::{Request, SeamClient};
use rikka_sync::Mutex;
use shell_kit::Placement;

use crate::aim::Mode;
use crate::error::{Error, Result};
use crate::frozen::Frozen;
use crate::preferences::Picture;
use crate::service::{CAPABILITY, FROZEN};

const THREAD: &str = "rikka-capture-freeze";

#[derive(Clone, Debug)]
pub(crate) enum FreezeFor {
    Picture(Picture),
    Pick(Mode),
}

type Landed = Arc<Mutex<Option<Result<Arc<Frozen>>>>>;

#[derive(Default)]
pub(crate) struct Freezing {
    landed: Landed,
    purpose: Option<FreezeFor>,
}

impl Freezing {
    #[must_use]
    pub(crate) fn is_running(&self) -> bool {
        self.purpose.is_some()
    }

    pub(crate) fn retarget_pick(&mut self, mode: Mode) -> bool {
        match &mut self.purpose {
            Some(FreezeFor::Pick(pending)) => {
                *pending = mode;
                true
            }
            Some(FreezeFor::Picture(_)) | None => false,
        }
    }

    pub(crate) fn start(
        &mut self,
        purpose: FreezeFor,
        places: Vec<Placement>,
        cursor: bool,
        seam: SeamClient,
    ) -> Result<()> {
        let landed = Arc::clone(&self.landed);
        std::thread::Builder::new()
            .name(THREAD.to_owned())
            .spawn(move || {
                let frozen = Frozen::take(&places, cursor).map(Arc::new);
                *landed.lock() = Some(frozen);
                seam.notify(Request::new(CAPABILITY, FROZEN));
            })
            .map_err(Error::Thread)?;
        self.purpose = Some(purpose);
        Ok(())
    }

    pub(crate) fn finish(&mut self) -> Option<(FreezeFor, Result<Arc<Frozen>>)> {
        let frozen = self.landed.lock().take()?;
        Some((self.purpose.take()?, frozen))
    }
}

impl std::fmt::Debug for Freezing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Freezing")
            .field("purpose", &self.purpose)
            .finish_non_exhaustive()
    }
}
