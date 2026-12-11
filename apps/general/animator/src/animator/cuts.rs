use animator_cast::{Subject, time_of};
use animator_edit::{Change, Key, KeyId};
use animator_inspector::CutEditing;
use animator_motion::{Cut, CutKey};
use animator_sheet::Lane;
use rustc_hash::FxHashSet;

use crate::animator::Animator;

impl Animator {
    pub(super) fn cut_key(&self, frame: u32) -> Key {
        Key::Cut(CutKey {
            frame,
            cut: self.cut_now(),
        })
    }
}

impl CutEditing for Animator {
    fn cut_now(&self) -> Cut {
        let time = time_of(self.transport.frame());
        self.camera_motion()
            .map_or(Cut::Scene, |motion| motion.cut_at(time).clone())
    }

    fn cut_to(&mut self, cut: Cut) {
        let frame = self.transport.frame();
        self.lay(Subject::Camera, vec![Key::Cut(CutKey { frame, cut })]);
    }

    fn key_cut(&mut self) {
        let key = self.cut_key(self.transport.frame());
        self.lay(Subject::Camera, vec![key]);
    }

    fn clear_cuts(&mut self) {
        let Some(motion) = self.camera_motion() else {
            return;
        };
        let ids: FxHashSet<KeyId> = motion
            .cuts()
            .keys(&())
            .iter()
            .map(|key| KeyId::new(Lane::Cut, key.frame))
            .collect();
        self.commit(Subject::Camera, Change::deleting(&*motion, &ids));
    }
}
