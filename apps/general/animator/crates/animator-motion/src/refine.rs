use animator_body::{Body, HumanPose, Side};
use animator_fit::Physique;
use animator_refine::{Comparison, Performance, Request, refine};

use crate::import::{Acting, Precision, Seeds, Target};
use crate::part::Part;
use crate::take::Take;
use crate::{FRAMES_PER_WORKER, PARALLEL};

const REFINING: f32 = 0.8;

/// A take whose body keys were refined, with its [`Comparison`] where the [`Request`] asked for it.
#[derive(Clone, Debug)]
pub struct Refinement {
    pub take: Take,
    pub comparison: Option<Comparison>,
}

impl Take {
    /// Whether the take moves the target's body, so that there is something to refine.
    #[must_use]
    pub fn moves_body(&self, target: Target<'_>) -> bool {
        match &self.human {
            Some(human) => human.moves_body(),
            None => self.keys_body_bones(target),
        }
    }

    /// Refines the humanoid keys as `request` asks and keys the result anew. Gaze, pinned hands and
    /// everything beside the body stay. Returns nothing without body keys or when stopped.
    #[must_use]
    pub fn refined(
        &self,
        body: &Body,
        physique: Option<&Physique>,
        request: Request<'_>,
    ) -> Option<Refinement> {
        let human = self.human.as_ref().filter(|human| human.moves_body())?;
        let (poses, pinned): (Vec<HumanPose>, Vec<[f32; 2]>) = PARALLEL
            .grain(FRAMES_PER_WORKER)
            .collect(human.last_frame() as usize + 1, |frame| {
                let sample = human.sample(frame as f32, body.rest_pose());
                let pinned = Side::BOTH.map(|side| sample.pins[side.arm().index()].weight);
                (sample.held(body), pinned)
            })
            .into_iter()
            .unzip();
        let refined = refine(
            Performance {
                body,
                physique,
                poses: &poses,
                pinned: &pinned,
            },
            Request {
                proceed: &|share| (request.proceed)(share * REFINING),
                ..request
            },
        )?;
        let held: Vec<[bool; 2]> = pinned
            .iter()
            .map(|pinned| pinned.map(|weight| weight >= 1.0))
            .collect();
        let acting = Acting {
            poses: &refined.poses,
            parts: &Part::BODY,
            pinned: Some(&held),
            seeds: &Seeds::from_motion(human),
            precision: Precision::REFINED,
        };
        let mut after = acting.keyed(body);
        after.settings = human.settings.clone();
        for key in human.parts().keys(&Part::Gaze) {
            after.insert(key.clone());
        }
        (request.proceed)(1.0).then(|| Refinement {
            take: Take {
                human: Some(after),
                ..self.clone()
            },
            comparison: refined.comparison,
        })
    }
}
