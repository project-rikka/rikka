use animator_cast::{FigureId, MmdPlace, Subject};
use animator_edit::Key;
use animator_inspector::OutsideEditing;
use animator_motion::{FollowKey, OutsideParent, OutsideParentKey, ParentSubject};
use animator_prop::Anchor;
use animator_sheet::Lane;
use animator_stage::Local;
use rikka_model::mmd::VmdBoneFrame;

use crate::animator::Animator;

impl Animator {
    pub(crate) fn key_outside_parent(&mut self, figure: FigureId, subject: ParentSubject) {
        let frame = self.transport.frame();
        let parent = self
            .take_of(figure)
            .outside_parent_at(&subject, frame as f32)
            .clone();
        self.lay(
            Subject::Figure(figure),
            vec![Key::OutsideParent(OutsideParentKey {
                subject,
                frame,
                parent,
            })],
        );
    }

    fn holding_local(&self, figure: FigureId, bone: &str, parent: &OutsideParent) -> Option<Local> {
        let name = &self.cast.figure(figure)?.name;
        self.stage
            .lock()
            .holding_local(name, bone, parent, self.transport.frame())
    }

    fn held_key(&self, figure: FigureId, bone: String, local: Local) -> Key {
        let frame = self.transport.frame();
        let take = self.take_of(figure);
        let standing = take.bones.key(&bone, frame);
        Key::Bone(VmdBoneFrame {
            bone,
            frame,
            translation: local.translation,
            rotation: local.rotation,
            interpolation: standing.map_or(self.fresh_curves().bone(), |standing| {
                standing.interpolation
            }),
            physics_off: standing.is_some_and(|standing| standing.physics_off),
        })
    }

    pub(crate) fn follow_key(&self, frame: u32) -> Option<Key> {
        let anchor = self.stage.lock().current_follow();
        let keyed = self
            .camera_motion()
            .is_some_and(|motion| !motion.follows().is_empty());
        (keyed || anchor.is_some()).then_some(Key::Follow(FollowKey { frame, anchor }))
    }

    fn halt(&mut self) {
        if self.transport.is_playing() {
            self.transport.pause();
        }
    }
}

impl OutsideEditing for Animator {
    fn chosen_parent_subject(&self) -> Option<ParentSubject> {
        match self.timeline.chosen_lane()? {
            Lane::Bone(name) => Some(ParentSubject::Bone(name)),
            Lane::OutsideParent(subject) => Some(subject),
            _ => None,
        }
    }

    fn relative_place(
        &self,
        figure: FigureId,
        bone: &str,
        parent: &OutsideParent,
    ) -> Option<MmdPlace> {
        let local = self.holding_local(figure, bone, parent)?;
        Some(MmdPlace::of(local.translation, local.rotation))
    }

    fn register_outside_parents(&mut self, figure: FigureId, shown: ParentSubject) {
        self.halt();
        let frame = self.transport.frame();
        let drafted = self
            .controls
            .take_outside_draft(figure, frame)
            .map(|draft| draft.into_parents())
            .unwrap_or_default();
        if drafted.is_empty() {
            self.key_outside_parent(figure, shown);
            return;
        }
        let keys = drafted
            .into_iter()
            .map(|(subject, parent)| {
                Key::OutsideParent(OutsideParentKey {
                    subject,
                    frame,
                    parent,
                })
            })
            .collect();
        self.lay(Subject::Figure(figure), keys);
    }

    fn register_relative_place(&mut self, figure: FigureId, bone: String, parent: OutsideParent) {
        self.halt();
        let Some(local) = self.holding_local(figure, &bone, &parent) else {
            return;
        };
        let key = self.held_key(figure, bone, local);
        self.lay(Subject::Figure(figure), vec![key]);
    }

    fn current_follow(&self) -> Option<Anchor> {
        self.stage.lock().current_follow()
    }

    fn follow_bone(&mut self, anchor: Option<Anchor>) {
        let mut stage = self.stage.lock();
        let was = stage.current_follow();
        let left = was
            .as_ref()
            .filter(|_| anchor.is_none())
            .and_then(|_| stage.mount());
        let mounting = was.is_none() && anchor.is_some();
        stage.set_follow(anchor);
        if mounting {
            stage.reframe(|shot, _| *shot = shot.mounted());
        }
        if let Some(left) = left {
            let at = left.w_axis.truncate();
            stage.reframe(|shot, _| *shot = shot.dismounted(at));
        }
    }
}
