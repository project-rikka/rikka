use std::collections::BTreeSet;

use rikka_app::prelude::*;
use rikka_ui::motion;
use video_editor_project::{Marker, MarkerId, Markers};

use crate::timeline::appearing::eased;

const ARRIVE: &str = "video-editor-flag-arrive";
const LEAVE: &str = "video-editor-flag-leave";

#[derive(Debug, Default)]
pub(super) struct Flags {
    seen: Option<Markers>,
    arrived: BTreeSet<MarkerId>,
    leaving: Vec<(MarkerId, Marker)>,
}

impl Flags {
    pub(super) fn observe(&mut self, markers: &Markers) {
        self.arrived.clear();
        let Some(seen) = &self.seen else {
            self.seen = Some(markers.clone());
            return;
        };
        if seen == markers {
            return;
        }
        self.arrived.extend(
            markers
                .iter()
                .map(|(id, _)| id)
                .filter(|id| seen.get(*id).is_none()),
        );
        let left: Vec<(MarkerId, Marker)> = seen
            .iter()
            .filter(|(id, _)| markers.get(*id).is_none())
            .map(|(id, marker)| (id, marker.clone()))
            .collect();
        self.leaving.extend(left);
        self.seen = Some(markers.clone());
    }

    pub(super) fn arrival(&self, ctx: &mut PaintCtx<'_>, id: MarkerId) -> f32 {
        let begins = self.arrived.contains(&id).then_some(false);
        eased(ctx, (ARRIVE, id), true, begins, motion::ARRIVAL)
    }

    pub(super) fn departure(&self, ctx: &mut PaintCtx<'_>, id: MarkerId) -> f32 {
        eased(ctx, (LEAVE, id), false, Some(true), motion::ARRIVAL)
    }

    pub(super) fn leaving(&self) -> &[(MarkerId, Marker)] {
        &self.leaving
    }

    pub(super) fn retire(&mut self, done: &[MarkerId]) {
        self.leaving.retain(|(id, _)| !done.contains(id));
    }
}
