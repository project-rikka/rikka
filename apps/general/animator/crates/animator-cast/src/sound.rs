use std::sync::Arc;

use animator_sheet::Sheet;
use animator_sound::{Arrangement, SoundTrack, TrackId};

#[derive(Debug, Default)]
pub(crate) struct Score {
    arrangement: Arc<Arrangement>,
    sheets: Vec<(Arc<SoundTrack>, Arc<Sheet>)>,
}

impl Score {
    pub(crate) fn arrangement(&self) -> &Arc<Arrangement> {
        &self.arrangement
    }

    pub(crate) fn set(&mut self, arrangement: Arc<Arrangement>) {
        let sheets = arrangement
            .tracks()
            .iter()
            .map(|track| {
                let kept = self
                    .sheets
                    .iter()
                    .find(|(held, _)| Arc::ptr_eq(held, track))
                    .map(|(_, sheet)| Arc::clone(sheet));
                let sheet = kept.unwrap_or_else(|| Arc::new(Sheet::sound(track)));
                (Arc::clone(track), sheet)
            })
            .collect();
        self.sheets = sheets;
        self.arrangement = arrangement;
    }

    pub(crate) fn sheet(&self, id: TrackId) -> Option<&Arc<Sheet>> {
        self.sheets
            .iter()
            .find(|(track, _)| track.id() == id)
            .map(|(_, sheet)| sheet)
    }

    pub(crate) fn last_key(&self) -> u32 {
        self.arrangement
            .tracks()
            .iter()
            .map(|track| track.automation().last_frame())
            .max()
            .unwrap_or(0)
    }
}
