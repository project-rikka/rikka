use animator_cast::{Poser, settle};
use rikka_model::mmd::FRAMES_PER_SECOND;
use rikka_physics::{LiveInputs, LivePose, Tick};
use rikka_physics_tailor::Wind;

use super::PhysicsError;
use super::bones::Bones;
use super::cloth_assets::ClothAssets;
use crate::actor::Actor;
use crate::holding::{self, Performer};

pub(super) struct Posing<'a> {
    pub(super) actors: &'a mut [Actor],
    pub(super) assets: &'a ClothAssets,
    pub(super) bones: &'a mut Bones,
    pub(super) wind: Wind,
    pub(super) posed: f32,
    pub(super) seeking: bool,
    pub(super) failure: Option<PhysicsError>,
}

impl Posing<'_> {
    pub(super) fn animate_to(&mut self, time: f32) {
        if self.posed != time {
            animate_actors(self.actors, time);
            self.posed = time;
        }
    }

    pub(super) fn advance(&mut self, tick: Tick) {
        self.animate_to(tick.time);
        let seeking = std::mem::take(&mut self.seeking);
        if self.failure.is_some() {
            return;
        }
        if let Err(error) = self.bones.advance(self.actors, tick, seeking, self.wind) {
            self.failure = Some(error);
        }
    }
}

impl LivePose for Posing<'_> {
    fn pose(&mut self, tick: Tick) -> LiveInputs<'_> {
        self.advance(tick);
        let handling: Vec<_> = self
            .actors
            .iter()
            .map(|actor| actor.id.slot())
            .zip(holding::handling(
                tick.time,
                &performers(self.actors, self.assets, true),
            ))
            .collect();
        LiveInputs::new()
            .wind(self.wind)
            .figures(
                self.actors
                    .iter()
                    .map(|actor| (actor.id.slot(), &actor.instance)),
            )
            .handling(handling)
    }
}

pub(crate) fn animate_actors(actors: &mut [Actor], time: f32) {
    let moved: Vec<bool> = actors.iter_mut().map(|actor| actor.animate(time)).collect();
    let mut posers: Vec<Poser<'_>> = actors
        .iter_mut()
        .zip(moved)
        .map(|(actor, moved)| actor.poser(moved))
        .collect();
    settle(&mut posers, time * FRAMES_PER_SECOND);
}

pub(super) fn performers<'a>(
    actors: &'a [Actor],
    assets: &'a ClothAssets,
    enabled: bool,
) -> Vec<Performer<'a>> {
    actors
        .iter()
        .map(|actor| Performer {
            key: actor.id.number(),
            name: &actor.name,
            instance: &actor.instance,
            pinches: actor.pinches,
            holds: actor.holds(),
            cloth_asset: assets
                .current(actor.id)
                .filter(|_| enabled)
                .map(|asset| &asset.cloth_asset),
        })
        .collect()
}
