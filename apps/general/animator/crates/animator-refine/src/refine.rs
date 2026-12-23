use animator_body::{Body, HumanPose};
use animator_fit::{Physique, Proceed};

use crate::balance::balance;
use crate::breath::breathe;
use crate::contact::Contacts;
use crate::coordinate::coordinate;
use crate::drag::drag;
use crate::flow::flow;
use crate::footing::plant;
use crate::grasp::Grasps;
use crate::joints::ease_joints;
use crate::measure::{Comparison, Measures};
use crate::pace::{calm_arms, calm_body, pace};
use crate::recipe::{Dial, Recipe};
use crate::score::{Score, worlds_of};
use crate::stagger::stagger;
use crate::steady::steady;
use crate::style::style;

const FITTING: (f32, f32) = (0.6, 0.9);

/// A motion to refine: a pose per frame at 30 frames per second, on the body that performs it.
#[derive(Clone, Copy, Debug)]
pub struct Performance<'a> {
    pub body: &'a Body,
    /// The body's shape, without which limbs cannot be moved out of it.
    pub physique: Option<&'a Physique>,
    pub poses: &'a [HumanPose],
    /// Per frame, how firmly the left and right hand are pinned in place, from 0 to 1.
    pub pinned: &'a [[f32; 2]],
}

/// How a motion is to be refined.
#[derive(Clone, Copy)]
pub struct Request<'a> {
    pub recipe: &'a Recipe,
    /// Whether to compare the motion before and after.
    pub measured: bool,
    /// Hears of the progress and may stop the work.
    pub proceed: Proceed<'a>,
}

impl std::fmt::Debug for Request<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Request")
            .field("recipe", self.recipe)
            .field("measured", &self.measured)
            .finish_non_exhaustive()
    }
}

/// A refined motion, with its [`Comparison`] where the [`Request`] asked for it.
#[derive(Clone, Debug)]
pub struct Refined {
    pub poses: Vec<HumanPose>,
    pub comparison: Option<Comparison>,
}

/// Refines a motion by a recipe, keeping its poses and its beat. Returns nothing when the request
/// stops the work.
#[must_use]
pub fn refine(performance: Performance<'_>, request: Request<'_>) -> Option<Refined> {
    let Request {
        recipe,
        measured,
        proceed,
    } = request;
    let Performance {
        body,
        physique,
        poses,
        pinned,
    } = performance;
    assert_eq!(
        poses.len(),
        pinned.len(),
        "every pose tells its pinned hands"
    );
    assert!(!poses.is_empty(), "a motion holds at least one pose");
    let strength = |dial: Dial| recipe.get(dial);
    let go_on = |share: f32| proceed(share).then_some(());

    let mut steadied = poses.to_vec();
    steady(body, &mut steadied, strength(Dial::Steady));
    pace(body, &mut steadied, strength(Dial::Joints));
    go_on(0.1)?;
    let worlds = worlds_of(body, &steadied);
    let contacts = Contacts::new(body, &worlds);
    let measures = |poses: &[HumanPose]| Measures::new(body, physique, poses, &contacts);
    let before = measured.then(|| measures(poses));
    let grasps = Grasps::new(body, worlds, poses, pinned);
    go_on(0.2)?;

    let mut poses = steadied.clone();
    if !recipe.fitting(false).is_neutral() {
        style(body, &mut poses, strength(Dial::Size), strength(Dial::Snap));
        let mut score = Score::new(body, poses);
        flow(&mut score, &contacts, strength(Dial::Flow));
        stagger(&mut score, strength(Dial::FollowThrough));
        go_on(0.3)?;
        coordinate(&mut score, strength(Dial::Coordination));
        go_on(0.4)?;
        balance(&mut score, &contacts, strength(Dial::Balance));
        breathe(&mut score, strength(Dial::Breath));
        drag(
            &mut score,
            |bone, at| grasps.freedom(bone, at),
            strength(Dial::FollowThrough),
        );
        ease_joints(&mut score, strength(Dial::Joints));
        go_on(0.5)?;
        plant(
            &mut score,
            &contacts,
            strength(Dial::Footing),
            strength(Dial::Joints),
        );
        calm_body(body, &steadied, &mut score.poses);
        grasps.restore(&mut score);
        poses = score.poses;
        calm_arms(body, &steadied, &mut poses, |bone, at| {
            grasps.freedom(bone, at)
        });
        go_on(FITTING.0)?;
    }
    if let Some(physique) = physique.filter(|_| recipe.fits) {
        let held: Vec<[bool; 2]> = pinned
            .iter()
            .map(|pinned| pinned.map(|weight| weight > 0.0))
            .collect();
        let (from, to) = FITTING;
        poses = physique.fit(body, &poses, &held, &|share| {
            proceed(from + (to - from) * share)
        })?;
    }
    let comparison = before.map(|before| Comparison {
        before,
        after: measures(&poses),
    });
    go_on(1.0)?;
    Some(Refined { poses, comparison })
}
