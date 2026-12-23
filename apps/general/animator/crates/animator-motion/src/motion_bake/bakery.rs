use std::ops::Range;
use std::sync::Arc;

use animator_body::{Body, HumanPose, Worlds};
use animator_fit::Physique;
use rikka_model_core::Transform;
use rikka_model_core::glam::{Quat, Vec3};

use crate::jiggle::Jiggles;
use crate::motion::HumanMotion;
use crate::tuning::CHUNK_FRAMES;
use crate::{FRAMES_PER_WORKER, PARALLEL};

#[derive(Clone, Debug)]
pub(super) struct BakeFrame {
    pub(super) pose: HumanPose,
    pub(super) locals: Vec<Transform>,
    pub(super) lobes: Vec<Quat>,
}

#[derive(Debug)]
pub(super) struct Chunk {
    pub(super) jiggles: Jiggles,
    pub(super) frames: Vec<BakeFrame>,
}

#[derive(Clone, Copy)]
pub(super) struct Bakery<'a> {
    pub(super) body: &'a Body,
    pub(super) physique: Option<&'a Physique>,
    pub(super) motion: &'a HumanMotion,
    pub(super) eyes: &'a [Vec3],
}

impl Bakery<'_> {
    pub(super) fn bake(&self, span: Range<u32>, jiggles: &mut Jiggles) -> Vec<Arc<Chunk>> {
        let body = self.body;
        let count = (span.end - span.start) as usize;
        let posed: Vec<(HumanPose, Vec<Transform>)> =
            PARALLEL.grain(FRAMES_PER_WORKER).collect(count, |at| {
                let frame = span.start + at as u32;
                let pose = self
                    .motion
                    .sample(frame as f32, body.rest_pose())
                    .reached(body, || self.eyes[frame as usize]);
                (pose, body.locals(&pose))
            });
        let (poses, locals): (Vec<HumanPose>, Vec<Vec<Transform>>) = posed.into_iter().unzip();
        let (checkpoints, lobes) = self.jiggled(jiggles, &poses);
        let mut frames = poses
            .into_iter()
            .zip(locals)
            .zip(lobes)
            .map(|((pose, locals), lobes)| BakeFrame {
                pose,
                locals,
                lobes,
            });
        checkpoints
            .into_iter()
            .map(|jiggles| {
                Arc::new(Chunk {
                    jiggles,
                    frames: frames.by_ref().take(CHUNK_FRAMES as usize).collect(),
                })
            })
            .collect()
    }

    fn jiggled(
        &self,
        jiggles: &mut Jiggles,
        poses: &[HumanPose],
    ) -> (Vec<Jiggles>, Vec<Vec<Quat>>) {
        let body = self.body;
        let strength = self.motion.settings.jiggle;
        let chunk = CHUNK_FRAMES as usize;
        if strength <= 0.0 || body.lobes().is_empty() {
            let checkpoints = vec![jiggles.clone(); poses.len().div_ceil(chunk)];
            return (checkpoints, vec![Vec::new(); poses.len()]);
        }
        let surroundings: Vec<(Worlds, Vec<Vec3>)> =
            PARALLEL
                .grain(FRAMES_PER_WORKER)
                .collect(poses.len(), |at| {
                    let worlds = body.fk(&poses[at]);
                    let obstacles = self
                        .physique
                        .map(|physique| physique.reaching(&worlds).collect())
                        .unwrap_or_default();
                    (worlds, obstacles)
                });
        let mut checkpoints = Vec::with_capacity(poses.len().div_ceil(chunk));
        let lobes = surroundings
            .iter()
            .enumerate()
            .map(|(at, (worlds, obstacles))| {
                if at % chunk == 0 {
                    checkpoints.push(jiggles.clone());
                }
                jiggles.step(body, worlds, strength, obstacles)
            })
            .collect();
        (checkpoints, lobes)
    }
}
