use animator_body::HumanBone;
use animator_solve::smoothstep;

use crate::score::{Score, reworked, turns_of, upper_bones};
use crate::series::{box_mean, sampled, speeds};

const WINDOW: usize = 15;
const FARTHEST_LAG: isize = 3;
const LAG_MARGIN: f32 = 0.04;
const ALIKE: (f32, f32) = (0.35, 0.75);
const STILL_VARIANCE: f32 = 1e-9;

fn delay(bone: HumanBone) -> f32 {
    use HumanBone as B;
    match bone {
        B::Spine => -0.6,
        B::Chest => -0.3,
        B::UpperChest => -0.1,
        B::Neck => 0.2,
        B::Head => 0.5,
        B::LeftShoulder | B::RightShoulder => -0.2,
        B::LeftUpperArm | B::RightUpperArm => 0.1,
        B::LeftLowerArm | B::RightLowerArm => 0.6,
        B::LeftHand | B::RightHand => 1.2,
        _ => 1.7,
    }
}

pub(crate) fn stagger(score: &mut Score<'_>, strength: f32) {
    if strength <= 0.0 {
        return;
    }
    let body = score.body;
    let bones = upper_bones(body);
    reworked(body, &mut score.poses, &bones, |poses, bone, turns| {
        let parent = body.parent(bone)?;
        let leading = speeds(&turns_of(body, poses, parent));
        let together = together(&leading, &speeds(&turns));
        let most = delay(bone) * strength;
        Some(
            together
                .iter()
                .enumerate()
                .map(|(at, share)| sampled(&turns, at as f32 - most * share))
                .collect(),
        )
    });
}

fn together(leading: &[f32], following: &[f32]) -> Vec<f32> {
    let centred = |values: &[f32]| -> Vec<f32> {
        values
            .iter()
            .zip(box_mean(values, WINDOW))
            .map(|(value, mean)| value - mean)
            .collect()
    };
    let (leading, following) = (centred(leading), centred(following));
    let power = |values: &[f32]| {
        let squares: Vec<f32> = values.iter().map(|value| value * value).collect();
        box_mean(&squares, WINDOW)
    };
    let (one, two) = (power(&leading), power(&following));
    let alike = |lag: isize| {
        let products: Vec<f32> = (0..leading.len())
            .map(|at| {
                let later = at.saturating_add_signed(lag).min(following.len() - 1);
                leading[at] * following[later]
            })
            .collect();
        box_mean(&products, WINDOW)
    };
    let now = alike(0);
    let mut best = now.clone();
    for lag in (-FARTHEST_LAG..=FARTHEST_LAG).filter(|lag| *lag != 0) {
        for (best, value) in best.iter_mut().zip(alike(lag)) {
            *best = best.max(value);
        }
    }
    let shares: Vec<f32> = (0..now.len())
        .map(|at| {
            let power = (one[at] * two[at]).sqrt();
            if power <= STILL_VARIANCE {
                return 0.0;
            }
            let (now, best) = (now[at] / power, best[at] / power);
            smoothstep(ALIKE, now) * (1.0 - smoothstep((0.0, LAG_MARGIN), best - now))
        })
        .collect();
    box_mean(&box_mean(&shares, WINDOW), WINDOW)
}
