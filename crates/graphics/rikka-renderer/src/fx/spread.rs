use rikka_types::{Lens, Rect, RoundedRect};

use crate::fx::body::Body;
use crate::fx::effect::PostEffect;
use crate::fx::recipe::{Optics, Recipe};
use crate::fx::refraction::Rim;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spread {
    pane: Rect,
    region: Rect,
    softened: f32,
    edge: f32,
    rim: Option<Rim>,
}

impl Spread {
    pub fn new(
        shape: RoundedRect,
        effect: &dyn PostEffect,
        lens: Option<Lens>,
        body: Body,
    ) -> Spread {
        Spread::from(
            &Recipe {
                effect,
                shape,
                lens,
                body,
            }
            .optics(),
        )
    }

    pub fn reads(&self) -> f32 {
        let (pane, region) = (self.pane, self.region);
        (pane.min_x() - region.min_x())
            .max(pane.min_y() - region.min_y())
            .max(region.max_x() - pane.max_x())
            .max(region.max_y() - pane.max_y())
            .max(0.0)
    }

    pub fn stale_regions(&self, changed: Rect, stale: &mut Vec<Rect>) {
        let Some(seen) = changed.intersection(&self.region) else {
            return;
        };
        let shown = self.pane.inflate(self.edge);
        let softened = seen.inflate(self.softened);
        let start = stale.len();
        stale.push(softened);
        if let Some(rim) = self.rim {
            rim.showing(softened, stale);
        }
        let mut count = start;
        for index in start..stale.len() {
            if let Some(reached) = stale[index].intersection(&shown) {
                stale[count] = reached;
                count += 1;
            }
        }
        stale.truncate(count);
    }
}

impl From<&Optics> for Spread {
    fn from(optics: &Optics) -> Spread {
        Spread {
            pane: optics.pane,
            region: optics.region,
            softened: optics.softened,
            edge: optics.passes.last().map_or(0.0, |pass| 2.0 / pass.scale) + 2.0,
            rim: optics.rim,
        }
    }
}
