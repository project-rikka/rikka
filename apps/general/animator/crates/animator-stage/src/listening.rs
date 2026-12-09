use std::sync::Arc;

use animator_prop::PropKind;
use animator_sound::{Poses, Source};
use rikka_model::glam::Mat4;

use crate::Stage;
use crate::render::Render;
use crate::scene::Scene;

pub type Hearing = Arc<dyn Fn(Poses) + Send + Sync>;

impl Stage {
    pub fn listen(&mut self, anchors: Option<Vec<Source>>) {
        let anchors: Option<Arc<[Source]>> = anchors.map(Arc::from);
        if self.scene.listening.as_deref() != anchors.as_deref() {
            self.change().listening = anchors;
        }
    }
}

impl Render {
    pub fn hear_with(&mut self, hearing: Hearing) {
        self.hearing = Some(hearing);
    }

    pub(crate) fn hear(&self, scene: &Scene, view: Mat4, time: f32) {
        if let (Some(anchors), Some(hearing)) = (&scene.listening, &self.hearing) {
            hearing(self.poses(anchors, view, time));
        }
    }

    pub(crate) fn poses(&self, anchors: &[Source], view: Mat4, time: f32) -> Poses {
        let mut poses = Poses::new(f64::from(time), view);
        for source in anchors {
            if let Some(world) = self.anchor_world(source) {
                poses.place(source.clone(), world);
            }
        }
        poses
    }

    pub(crate) fn anchor_world(&self, source: &Source) -> Option<Mat4> {
        match source {
            Source::Free => None,
            Source::Bone(anchor) => self
                .actors
                .iter()
                .find(|actor| actor.name == anchor.figure)?
                .bone_world(&anchor.bone),
            Source::Stage => self
                .props
                .iter()
                .find(|actor| actor.member.prop.kind == PropKind::Stage)
                .map(|actor| actor.world()),
            Source::Accessory { name } => self
                .props
                .iter()
                .find(|actor| {
                    actor.member.prop.kind == PropKind::Accessory && actor.member.prop.name == *name
                })
                .map(|actor| actor.world()),
        }
    }
}
