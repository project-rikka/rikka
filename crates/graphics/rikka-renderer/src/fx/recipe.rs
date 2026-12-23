use std::hash::{Hash, Hasher};

use rikka_types::{Lens, Rect, RoundedRect};

use crate::fx::body::Body;
use crate::fx::effect::{
    BackdropPass, PassList, PostEffect, accumulate_reach, first_write_rounding, spread_of,
};
use crate::fx::executor::copy_pass;
use crate::fx::refraction::{Refraction, Rim};

#[derive(Clone, Copy)]
pub(crate) struct Recipe<'a> {
    pub effect: &'a dyn PostEffect,
    pub shape: RoundedRect,
    pub lens: Option<Lens>,
    pub body: Body,
}

impl<'a> Recipe<'a> {
    pub(crate) fn whole(effect: &'a dyn PostEffect, region: Rect) -> Recipe<'a> {
        Recipe {
            effect,
            shape: RoundedRect::rect(region),
            lens: None,
            body: Body::default(),
        }
    }

    pub(crate) fn plan(&self, viewport: Rect) -> Plan {
        self.optics().plan(viewport)
    }

    pub(crate) fn refraction(&self) -> Option<Refraction> {
        Some(Refraction::new(self.lens?, self.shape, self.body))
    }

    pub(crate) fn optics(&self) -> Optics {
        self.optics_in(Vec::new())
    }

    pub(crate) fn optics_in(&self, mut passes: Vec<BackdropPass>) -> Optics {
        passes.clear();
        let mut list = PassList { passes };
        let pane = self.shape.rect;
        self.effect.passes(pane.size, &mut list);
        let refraction = self.refraction();
        if refraction.is_some() && list.passes.is_empty() {
            list.push(copy_pass());
        }
        let mut passes = list.passes;
        let softened = spread_of(&passes);
        accumulate_reach(&mut passes);
        let bending = refraction.filter(Refraction::bends);
        let region = bending.map_or_else(
            || pane.inflate(softened),
            |refraction| refraction.region(softened),
        );
        Optics {
            pane,
            region,
            confined: bending.is_some(),
            softened,
            rim: bending.and_then(|refraction| refraction.rim()),
            passes,
        }
    }
}

pub(crate) struct Optics {
    pub(crate) pane: Rect,
    pub(crate) region: Rect,
    pub(crate) softened: f32,
    pub(crate) rim: Option<Rim>,
    pub(crate) passes: Vec<BackdropPass>,
    confined: bool,
}

impl Optics {
    pub(crate) fn plan(self, viewport: Rect) -> Plan {
        let region = self
            .region
            .round_out()
            .intersection(&viewport)
            .unwrap_or(self.pane);
        Plan {
            region,
            signature: signature_of(&self.passes, self.confined.then_some(region)),
            source_reach: self.softened + first_write_rounding(&self.passes),
            passes: self.passes,
        }
    }
}

pub(crate) struct Plan {
    pub(crate) passes: Vec<BackdropPass>,
    pub(crate) region: Rect,
    pub(crate) signature: u64,
    source_reach: f32,
}

impl Plan {
    pub(crate) fn scale(&self) -> Option<f32> {
        Some(self.passes.last()?.scale)
    }

    pub(crate) fn source_of(&self, stale: Rect) -> Option<Rect> {
        stale
            .inflate(self.source_reach)
            .round_out()
            .intersection(&self.region)
    }

    pub(crate) fn writes(&self, stale: Rect, index: usize) -> Rect {
        stale.inflate(self.passes[index].stale_reach)
    }
}

fn signature_of(passes: &[BackdropPass], confined_to: Option<Rect>) -> u64 {
    let mut hasher = rustc_hash::FxHasher::default();
    for pass in passes {
        pass.shader.hash().hash(&mut hasher);
        pass.scale.to_bits().hash(&mut hasher);
        pass.extent.hash(&mut hasher);
        for value in pass.params {
            value.to_bits().hash(&mut hasher);
        }
    }
    confined_to
        .map(|region| [region.x(), region.y(), region.width(), region.height()].map(f32::to_bits))
        .hash(&mut hasher);
    hasher.finish()
}
