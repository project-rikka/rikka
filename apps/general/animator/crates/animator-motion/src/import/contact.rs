use animator_body::{Body, Side, Worlds};
use rikka_model_core::glam::Vec3;

use crate::tuning::{CONTACT_DRIFT, CONTACT_FRAMES, CONTACT_HEIGHT, CONTACT_SPEED};

pub(super) fn standing(body: &Body, worlds: &[Worlds], side: Side) -> Vec<bool> {
    let places: Vec<Vec3> = worlds
        .iter()
        .map(|worlds| worlds.position(side.foot()))
        .collect();
    let touching: Vec<bool> = worlds
        .iter()
        .enumerate()
        .map(|(at, posed)| {
            let neighbour = match at {
                0 => places.get(1),
                _ => places.get(at - 1),
            };
            let slide = neighbour.map_or(0.0, |other| places[at].distance(*other));
            body.sole_height(posed, side) < CONTACT_HEIGHT && slide < CONTACT_SPEED
        })
        .collect();
    let mut standing = vec![false; worlds.len()];
    let mut at = 0;
    while at < touching.len() {
        let end = (at..touching.len())
            .find(|later| !touching[*later] || places[*later].distance(places[at]) > CONTACT_DRIFT)
            .unwrap_or(touching.len());
        if touching[at] && end - at >= CONTACT_FRAMES {
            standing[at..end].fill(true);
        }
        at = end.max(at + 1);
    }
    standing
}
