use std::sync::Arc;

use animator_body::HumanPose;
use rikka_model_core::{Instance, NodeId};

use super::{
    FRAMES_PER_WORKER, Recording, Source, Target, human_motion, kept_bones, kept_switches,
};
use crate::PARALLEL;
use crate::detail_playback::DetailPlayback;
use crate::mode::Mode;
use crate::take::Take;
use crate::tuning::FRAMES_PER_SECOND;

impl Take {
    #[must_use]
    pub fn keys_body_bones(&self, target: Target<'_>) -> bool {
        (0..target.model.nodes.len())
            .map(|index| NodeId(index as u32))
            .filter(|node| target.drives(*node))
            .any(|node| {
                !self
                    .bones
                    .keys(target.model.node(node).name.as_str())
                    .is_empty()
            })
    }

    #[must_use]
    pub fn is_keyed_for(&self, mode: Mode, target: Target<'_>) -> bool {
        match mode {
            Mode::Easy => !self.keys_body_bones(target),
            Mode::Detail => self.human.is_none(),
        }
    }

    #[must_use]
    pub fn to_muscles(&self, target: Target<'_>) -> Take {
        let Some(body) = target.body else {
            return self.clone();
        };
        if !self.keys_body_bones(target) {
            return self.clone();
        }
        let driven = target.driven();
        let source = Source {
            model: target.model,
            body,
        };
        let recording = Recording {
            poses: performed(source, self),
            keyed: self
                .bones
                .all_keys()
                .filter_map(|key| Some((*driven.nodes.get(key.bone.as_str())?, key.frame)))
                .collect(),
        };
        let human = human_motion(source, body, &recording);
        let keeps = |name: &str| !driven.names(name);
        Take {
            human,
            bones: kept_bones(self.bones.all_keys(), keeps),
            switches: kept_switches(self.switches.all_keys(), keeps),
            ..self.clone()
        }
    }
}

fn performed(source: Source<'_>, take: &Take) -> Vec<HumanPose> {
    let detail = DetailPlayback::new(source.model, Arc::new(take.clone()));
    let frames = take.last_frame() as usize + 1;
    PARALLEL
        .grain(FRAMES_PER_WORKER)
        .concat_chunks(frames, |range| {
            let mut instance = Instance::new(Arc::clone(source.model));
            range
                .map(|frame| {
                    detail.pose(frame as f32 / FRAMES_PER_SECOND, &mut instance);
                    instance.refresh();
                    source.body.read(&instance)
                })
                .collect()
        })
}
