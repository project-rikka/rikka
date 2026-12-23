use std::sync::Arc;

use animator_motion::{Mode, MotionBake, Refinement, Take, Target};
use animator_refine::Request;
use rikka_model::Model;

use crate::playback::{Eye, Performer};

const REFINING_BONES: f32 = 0.6;

#[derive(Clone, Copy, Debug)]
pub struct Reforming<'a> {
    pub model: &'a Arc<Model>,
    pub performer: Performer<'a>,
    pub eye: &'a Eye,
    pub bake: Option<&'a MotionBake>,
}

/// Refines a figure's body motion in the form `mode` keeps it in. Returns nothing when the figure or
/// its take has no humanoid motion, or when the request stops the work.
pub fn refined(
    take: &Take,
    mode: Mode,
    reforming: Reforming<'_>,
    request: Request<'_>,
) -> Option<Refinement> {
    let body = reforming.performer.body?;
    let physique = reforming.performer.physique.map(|physique| &**physique);
    let refining = match mode {
        Mode::Easy => 1.0,
        Mode::Detail => REFINING_BONES,
    };
    let muscled = reformed(take, Mode::Easy, reforming);
    let refinement = muscled.as_ref().unwrap_or(take).refined(
        body,
        physique,
        Request {
            proceed: &|share| (request.proceed)(share * refining),
            ..request
        },
    )?;
    let fresh = Reforming {
        bake: None,
        ..reforming
    };
    match reformed(&refinement.take, mode, fresh) {
        Some(take) => (request.proceed)(1.0).then_some(Refinement { take, ..refinement }),
        None => Some(refinement),
    }
}

pub fn reformed(take: &Take, mode: Mode, reforming: Reforming<'_>) -> Option<Take> {
    let Reforming {
        model,
        performer,
        eye,
        bake,
    } = reforming;
    let body = performer.body?;
    let target = Target {
        model,
        body: Some(body),
        faces: performer.faces,
    };
    if take.is_keyed_for(mode, target) {
        return None;
    }
    match mode {
        Mode::Easy => Some(take.to_muscles(target)),
        Mode::Detail => {
            let human = take.human.as_ref()?;
            Some(match bake {
                Some(bake) => take.to_bones(model, body, bake),
                None => {
                    let bake = MotionBake::new(
                        Arc::clone(body),
                        performer.physique.cloned(),
                        human,
                        |frame| eye.at(frame),
                    );
                    take.to_bones(model, body, &bake)
                }
            })
        }
    }
}
