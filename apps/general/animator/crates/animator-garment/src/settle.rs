use rikka_model_core::glam::Mat4;
use rikka_model_core::{Instance, Model};
use rikka_physics_tailor::{Budget, ClothAsset, Loose, Obstacles};

use crate::drape::Drape;
use crate::error::Result;
use crate::grip::pins;
use crate::scenery::{MOST_OBSTACLES, cropped, gather, localized};
use crate::seat::Seating;

#[derive(Debug)]
pub struct Prepared {
    pub world: Mat4,
    pub asset: ClothAsset,
}

pub fn prepare(
    rest: &Model,
    drape: Drape,
    seating: Seating,
    scenery: &[Instance],
    budget: Budget,
) -> Result<Prepared> {
    let bounds = rest.bounds();
    let neighbourhood = seating.neighbourhood(&bounds);
    let mut around = Obstacles::default();
    for instance in scenery
        .iter()
        .filter(|instance| instance.bounds().overlaps(&neighbourhood, 0.0))
    {
        gather(instance, &neighbourhood, &mut around);
    }
    let pinned = drape.grip().map_or_else(Vec::new, |grip| pins(rest, grip));
    let world = seating.seat(rest, &pinned, &around);
    let placed = bounds.transformed(world);
    let region = Seating::Keep { world }.neighbourhood(&bounds);
    let near = cropped(&around, &region, placed.center(), MOST_OBSTACLES);
    let loose = Loose::new(budget)
        .pinned(pinned)
        .obstacles(localized(&near, world));
    Ok(Prepared {
        world,
        asset: ClothAsset::loose(rest, &loose)?,
    })
}
