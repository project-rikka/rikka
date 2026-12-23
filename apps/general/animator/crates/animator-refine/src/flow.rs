use animator_body::{Body, HumanPose};

use crate::PARALLEL;
use crate::contact::Contacts;
use crate::score::{Score, body_bones, reworked, roots_of, turns_of};
use crate::strokes::{Evenness, humanized, rounding};

pub(crate) fn flow(score: &mut Score<'_>, contacts: &Contacts, strength: f32) {
    if strength <= 0.0 {
        return;
    }
    let rounding = rounding(score.len());
    let flights = &contacts.ground.flights;
    let roots = humanized(&roots_of(&score.poses), &rounding, strength, flights);
    let bones = body_bones(score.body);
    reworked(score.body, &mut score.poses, &bones, |_, _, turns| {
        humanized(&turns, &rounding, strength, &[])
    });
    if let Some(roots) = roots {
        for (pose, root) in score.poses.iter_mut().zip(roots) {
            pose.root_pos = root;
        }
    }
    for foot in &mut score.feet {
        if let Some(points) = humanized(&foot.points, &rounding, strength, flights) {
            foot.points = points;
        }
        if let Some(turns) = humanized(&foot.turns, &rounding, strength, flights) {
            foot.turns = turns;
        }
    }
}

pub(crate) fn mechanical(body: &Body, poses: &[HumanPose]) -> f32 {
    PARALLEL
        .map(&body_bones(body), |bone| {
            Evenness::of(&turns_of(body, poses, *bone))
        })
        .into_iter()
        .fold(Evenness::of(&roots_of(poses)), Evenness::plus)
        .share()
}
