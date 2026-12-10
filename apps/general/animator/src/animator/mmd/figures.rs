use animator_inspector::MorphEditing;
use std::sync::Arc;

use animator_body::Expression;
use animator_cast::{FigureId, Subject};
use animator_edit::{Change, Key};
use animator_mmd_layout::{FacialWork, ModelWork, Stand};
use animator_motion::{Take, blink_keys};
use animator_sheet::Lane;
use rikka_model::mmd::VmdPropertyFrame;

use super::{Affine, MmdDialog};
use crate::animator::Animator;

impl Animator {
    fn switches_now(&self, id: FigureId) -> Option<VmdPropertyFrame> {
        let figure = self.cast.figure(id)?;
        let frame = self.transport.frame();
        let held = figure.take.switches.held_at(&(), frame).cloned();
        let iks: Vec<(String, bool)> = figure
            .skeleton
            .bones()
            .iter()
            .filter(|bone| bone.reaches)
            .map(|bone| {
                let on = held
                    .as_ref()
                    .and_then(|key| key.ik.iter().find(|(name, _)| *name == bone.name))
                    .is_none_or(|(_, on)| *on);
                (bone.name.clone(), on)
            })
            .collect();
        Some(VmdPropertyFrame {
            frame,
            visible: held.as_ref().is_none_or(|key| key.visible),
            ik: iks,
        })
    }

    fn lay_switches(&mut self, change: impl FnOnce(&mut VmdPropertyFrame)) {
        let Some(Subject::Figure(id)) = self.subject else {
            return;
        };
        let Some(mut switches) = self.switches_now(id) else {
            return;
        };
        change(&mut switches);
        self.lay(Subject::Figure(id), vec![Key::Switch(switches)]);
    }

    fn morphing_take(&self) -> Option<(FigureId, Arc<Take>)> {
        let Some(Subject::Figure(id)) = self.subject else {
            return None;
        };
        Some((id, Arc::clone(&self.cast.figure(id)?.take)))
    }

    pub(crate) fn register_all_morphs(&mut self) {
        let Some((id, take)) = self.morphing_take() else {
            return;
        };
        let Some((weights, _)) = self.morphs_now() else {
            return;
        };
        let frame = self.transport.frame();
        let names: Vec<String> = self
            .chosen_faces()
            .map(|faces| {
                faces
                    .morphs()
                    .iter()
                    .map(|morph| morph.name().to_owned())
                    .collect()
            })
            .unwrap_or_default();
        let keys = names
            .iter()
            .map(|morph| self.morph_key(&take, morph, frame, weights.weight(morph)))
            .collect();
        self.lay(Subject::Figure(id), keys);
        self.revert_morphs();
    }

    pub(crate) fn reset_all_morphs(&mut self) {
        self.express(|_, weights| {
            let morphs: Vec<String> = weights.iter().map(|(morph, _)| morph.to_owned()).collect();
            for morph in morphs {
                weights.set(&morph, 0.0);
            }
        });
    }

    pub(crate) fn open_morph_scale(&mut self) {
        self.open_mmd_dialog(MmdDialog::MorphScale(Affine::SAME));
    }

    pub(super) fn scale_morphs(&mut self, pair: Affine) {
        let Some((id, take)) = self.morphing_take() else {
            return;
        };
        let picked = self.timeline.picked();
        let keys: Vec<Key> = animator_edit::Keyed::gather_keys(&take, &picked)
            .into_iter()
            .filter_map(|key| match key {
                Key::Morph(mut morph) => {
                    morph.weight = pair.apply(morph.weight).clamp(0.0, 1.0);
                    Some(Key::Morph(morph))
                }
                _ => None,
            })
            .collect();
        self.commit(Subject::Figure(id), Change::laying(&take, keys));
        self.timeline.pick(picked);
    }

    pub(crate) fn open_blinks(&mut self) {
        let last = self.transport.last_frame();
        self.open_mmd_dialog(MmdDialog::Blink { from: 0, to: last });
    }

    pub(super) fn register_blinks(&mut self, from: u32, to: u32) {
        let Some((id, take)) = self.morphing_take() else {
            return;
        };
        let Some(blink) = self.chosen_faces().and_then(|faces| {
            faces
                .resolve(Expression::Blink.mmd_name())
                .map(str::to_owned)
        }) else {
            self.notice = Some(crate::wording::no_blink());
            return;
        };
        let (from, to) = (from.min(to), from.max(to));
        let seed = id.number() ^ u64::from(from).rotate_left(17) ^ u64::from(to);
        let blinks = blink_keys(seed, from, to);
        let count = blinks.iter().filter(|(_, weight)| *weight > 0.0).count();
        let keys: Vec<Key> = blinks
            .into_iter()
            .map(|(frame, weight)| self.morph_key(&take, &blink, frame, weight))
            .collect();
        self.lay(Subject::Figure(id), keys);
        self.notice = Some(crate::wording::blinks_added(count));
    }

    pub(crate) fn open_lip_shift(&mut self) {
        self.open_mmd_dialog(MmdDialog::LipShift(0));
    }
}

impl ModelWork for Animator {
    fn stand(&self) -> Stand {
        Animator::stand(self)
    }

    fn chosen_figure_id(&self) -> Option<FigureId> {
        match self.subject {
            Some(Subject::Figure(id)) => Some(id),
            _ => None,
        }
    }

    fn choose_figure(&mut self, figure: Option<FigureId>) {
        let subject = match (figure, self.subject) {
            (Some(id), _) => Subject::Figure(id),
            (None, Some(Subject::Figure(_)) | None) => Subject::Camera,
            (None, Some(subject)) => subject,
        };
        self.choose_subject(subject);
    }

    fn add_model(&mut self) {
        self.choose_models();
    }

    fn delete_figure(&mut self) {
        if let Some(Subject::Figure(_)) = self.subject {
            self.remove_subject();
        }
    }

    fn figure_visible(&self) -> Option<bool> {
        let id = self.chosen_figure_id()?;
        self.switches_now(id).map(|switches| switches.visible)
    }

    fn set_figure_visible(&mut self, visible: bool) {
        self.lay_switches(|switches| switches.visible = visible);
    }

    fn iks(&self) -> Vec<String> {
        self.chosen_figure_id()
            .and_then(|id| self.cast.figure(id))
            .map(|figure| {
                figure
                    .skeleton
                    .bones()
                    .iter()
                    .filter(|bone| bone.reaches)
                    .map(|bone| bone.name.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    fn ik_enabled(&self, ik: &str) -> bool {
        self.chosen_figure_id()
            .and_then(|id| self.switches_now(id))
            .and_then(|switches| switches.ik.into_iter().find(|(name, _)| name == ik))
            .is_none_or(|(_, on)| on)
    }

    fn set_ik(&mut self, ik: &str, on: bool) {
        self.lay_switches(|switches| {
            for (name, held) in &mut switches.ik {
                if name == ik {
                    *held = on;
                }
            }
        });
    }

    fn register_switches(&mut self) {
        self.in_undo_group(|animator| {
            animator.lay_switches(|_| {});
            if let (Some(Subject::Figure(id)), Some(Lane::OutsideParent(subject))) =
                (animator.subject, animator.timeline.chosen_lane())
            {
                animator.key_outside_parent(id, subject);
            }
        });
    }

    fn open_outside_parents(&mut self) {
        self.open_mmd_dialog(MmdDialog::OutsideParents);
    }
}

impl FacialWork for Animator {
    fn morph_weight(&self, morph: &str) -> f32 {
        self.morphs_now()
            .map_or(0.0, |(weights, _)| weights.weight(morph))
    }

    fn register_morph(&mut self, morph: &str) {
        let Some((id, take)) = self.morphing_take() else {
            return;
        };
        if self.transport.is_playing() {
            self.transport.pause();
        }
        let frame = self.transport.frame();
        let weight = self.morph_weight(morph);
        let key = self.morph_key(&take, morph, frame, weight);
        self.lay(Subject::Figure(id), vec![key]);
        let remaining: Vec<(String, f32)> = self
            .morphs_now()
            .map(|(_, pending)| {
                pending
                    .iter()
                    .filter(|(held, _)| *held != morph)
                    .map(|(held, weight)| (held.to_owned(), weight))
                    .collect()
            })
            .unwrap_or_default();
        self.stage
            .lock()
            .hold_morphs(id, frame, remaining.into_iter().collect());
    }
}
