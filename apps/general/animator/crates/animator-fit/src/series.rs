use std::borrow::Cow;
use std::ops::Range;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use animator_body::{Body, HumanPose};
use animator_solve::smoothstep;

use crate::PARALLEL;
use crate::intrusion::{Inside, PATH_FRAMES, intrusions, scan};
use crate::mover::{MOST, Mover, STILL};
use crate::physique::Physique;
use crate::solve::{Window, solve};

const BLOCK: usize = 64;
const OVERLAP: usize = 16;
const CONTEXT: usize = 2 * PATH_FRAMES;
const SCANNED_TOGETHER: usize = 32;

/// Hears how much of the work is done, from 0 to 1, and answers whether to go on.
pub type Proceed<'a> = &'a (dyn Fn(f32) -> bool + Sync);

type Turns = [Vec<[f32; MOST]>; Mover::ALL.len()];

struct Solved {
    block: usize,
    turns: Turns,
}

impl Physique {
    /// Moves limbs out of the body and its clothes throughout a motion. `pinned` tells per frame
    /// whether the left and right hand must stay in place. Returns nothing when `proceed` stops the
    /// work.
    #[must_use]
    pub fn fit(
        &self,
        body: &Body,
        poses: &[HumanPose],
        pinned: &[[bool; 2]],
        proceed: Proceed<'_>,
    ) -> Option<Vec<HumanPose>> {
        if poses.is_empty() {
            return Some(Vec::new());
        }
        let blocks: Vec<usize> = (0..=(poses.len() - 1 + OVERLAP) / BLOCK).collect();
        let (done, stopped) = (AtomicUsize::new(0), AtomicBool::new(false));
        let inside: Vec<Inside> = PARALLEL
            .grain(SCANNED_TOGETHER)
            .collect(poses.len(), |at| scan(self, body, &poses[at]));
        let solved = PARALLEL.map(&blocks, |block| {
            if stopped.load(Ordering::Relaxed) {
                return None;
            }
            let solved = self.window(body, poses, pinned, &inside, *block);
            let done = done.fetch_add(1, Ordering::Relaxed) + 1;
            if !proceed(done as f32 / blocks.len() as f32) {
                stopped.store(true, Ordering::Relaxed);
                return None;
            }
            Some(solved)
        });
        let solved: Vec<Solved> = solved.into_iter().collect::<Option<_>>()?;
        let fitted = poses
            .iter()
            .enumerate()
            .map(|(frame, pose)| {
                let mut pose = *pose;
                for mover in Mover::ALL {
                    let turns = blended(&solved, mover, frame)
                        .map(|value| value.signum() * (value.abs() - STILL).max(0.0));
                    mover.apply(body, &mut pose, &turns);
                }
                pose
            })
            .collect();
        Some(fitted)
    }

    fn window(
        &self,
        body: &Body,
        unfitted: &[HumanPose],
        pinned: &[[bool; 2]],
        inside: &[Inside],
        block: usize,
    ) -> Solved {
        let span = extent(block);
        let within = |frame: usize| frame.min(unfitted.len());
        let solving = within(span.start)..within(span.end);
        let context = within(span.start.saturating_sub(CONTEXT))..within(span.end + CONTEXT);
        let mut turns: Turns = std::array::from_fn(|_| vec![[0.0; MOST]; solving.len()]);
        if inside[solving.clone()].iter().all(Vec::is_empty) {
            return Solved { block, turns };
        }
        let mut poses = unfitted[context.clone()].to_vec();
        let mut inside = Cow::Borrowed(&inside[context.clone()]);
        let local = solving.start - context.start..solving.end - context.start;
        let mut detected = intrusions(self, body, &poses, &inside);
        for mover in Mover::ALL {
            let pinned: Vec<bool> = pinned[solving.clone()]
                .iter()
                .map(|pinned| match mover {
                    Mover::Arm(side) => pinned[side as usize],
                    Mover::Legs => false,
                })
                .collect();
            let solved = solve(&Window {
                physique: self,
                body,
                mover,
                poses: &poses[local.clone()],
                known: &detected[local.clone()],
                pinned: &pinned,
            });
            if mover == Mover::Legs && solved.iter().flatten().any(|value| *value != 0.0) {
                for (at, x) in local.clone().zip(&solved) {
                    mover.apply(body, &mut poses[at], x);
                    inside.to_mut()[at] = scan(self, body, &poses[at]);
                }
                detected = intrusions(self, body, &poses, &inside);
            }
            turns[mover.index()].copy_from_slice(&solved);
        }
        Solved { block, turns }
    }
}

fn extent(block: usize) -> Range<usize> {
    (block * BLOCK).saturating_sub(OVERLAP)..(block + 1) * BLOCK + OVERLAP
}

fn blended(solved: &[Solved], mover: Mover, frame: usize) -> [f32; MOST] {
    let mut sum = [0.0f32; MOST];
    let mut total = 0.0;
    let near = frame.saturating_sub(OVERLAP) / BLOCK..=(frame + OVERLAP) / BLOCK;
    for solution in near.filter_map(|at| solved.get(at)) {
        let span = extent(solution.block);
        if !span.contains(&frame) {
            continue;
        }
        let Some(turns) = solution.turns[mover.index()].get(frame - span.start) else {
            continue;
        };
        let weight = share(solution.block, frame);
        total += weight;
        for (sum, value) in sum.iter_mut().zip(turns) {
            *sum += weight * value;
        }
    }
    match total > 0.0 {
        true => sum.map(|value| value / total),
        false => sum,
    }
}

fn share(block: usize, frame: usize) -> f32 {
    let (from, to) = ((block * BLOCK) as f32, ((block + 1) * BLOCK) as f32);
    let (at, overlap) = (frame as f32 + 0.5, OVERLAP as f32);
    smoothstep((from - overlap, from + overlap), at)
        * smoothstep((-to - overlap, overlap - to), -at)
}
