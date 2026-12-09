use std::sync::Arc;

use animator_cast::Subject;
use animator_wind::WindMotion;

use crate::animator::Animator;

impl Animator {
    pub(crate) fn wind_motion(&self) -> Arc<WindMotion> {
        Arc::clone(&self.cast.wind().motion)
    }

    pub(super) fn update_wind(&mut self, change: impl FnOnce(&mut WindMotion)) {
        self.update::<WindMotion>(Subject::Wind, change);
    }
}
