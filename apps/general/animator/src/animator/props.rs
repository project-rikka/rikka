use std::sync::Arc;

use animator_cast::{Prop, PropId, PropRole, Subject};
use animator_document::PropRecord;
use animator_edit::{Change, Key, KeyId, KeyKind};
use animator_inspector::PropEditing;
use animator_motion::{CameraMotion, Incoming, Take};
use animator_prop::{
    AnchorKey, Board, BuiltinModel, Holder, PropKey, PropKind, PropLevels, PropMotion, PropSetting,
};
use animator_sheet::Lane;
use animator_stage::{Drafts, Unkeyed};
use animator_track::Tracks;
use rikka_app::prelude::*;
use rikka_dialog::Chooser;
use rikka_model::Model;
use rikka_model::mmd::VmdCurve;
use rikka_model_gpu::{Prepared, UploadOptions};
use rustc_hash::FxHashSet;

use super::{Animator, Batch, model_filter};
use crate::animator::settings::SettingSubject;
use crate::animator::subject_motion::SubjectMotion;
use crate::arrival::{Arriving, Placement, Rejection};
use crate::wording;

impl SettingSubject for PropRole {
    type Motion = Prop;
    type Setting = PropSetting;
    type Value = f32;
    type Key = PropKey;

    const KIND: KeyKind = KeyKind::Prop;

    fn subject(self) -> Subject {
        PropRole::subject(self)
    }

    fn tracks(motion: &Prop) -> &Tracks<PropKey> {
        motion.motion.tracks()
    }

    fn value_at(motion: &Prop, setting: PropSetting, frame: f32) -> f32 {
        motion.motion.value_at(setting, frame)
    }

    fn rest(motion: &mut Prop, setting: PropSetting, value: f32) {
        motion.motion.levels.set(setting, value);
    }

    fn rows(motion: &Prop) -> Vec<PropSetting> {
        motion.kind.settings().to_vec()
    }

    fn lane_setting(lane: &Lane) -> Option<PropSetting> {
        match lane {
            Lane::Prop(setting) => Some(*setting),
            _ => None,
        }
    }

    fn key(setting: PropSetting, frame: u32, value: f32, curve: VmdCurve) -> Key {
        Key::Prop(PropKey {
            setting,
            frame,
            value,
            curve,
        })
    }

    fn curve_of(key: &PropKey) -> VmdCurve {
        key.curve
    }

    fn held(drafts: &Drafts) -> &Unkeyed<Self, PropSetting, f32> {
        &drafts.props
    }

    fn held_mut(drafts: &mut Drafts) -> &mut Unkeyed<Self, PropSetting, f32> {
        &mut drafts.props
    }
}

impl Animator {
    pub(crate) fn choose_stage(&self) {
        self.choose_placed(tr!("animator.add.stage_title"), Placement::Stage);
    }

    pub(crate) fn choose_accessories(&self) {
        self.choose_placed(tr!("animator.add.accessory_title"), Placement::Accessory);
    }

    pub(crate) fn choose_placed(&self, title: Label, placement: Placement) {
        let chooser = Chooser::open(title.to_string())
            .parent(window_identifier())
            .accept_label(tr!("animator.add.accept").to_string())
            .multiple(placement != Placement::Stage)
            .filter(model_filter());
        self.run_chooser(chooser, move |animator, paths| {
            animator.queue(Arriving::Files(paths), placement);
        });
    }

    pub(crate) fn add_camera(&mut self) {
        let mut camera = Prop::camera(self.cast.unique_item_name(&wording::camera_name()));
        camera.motion.levels = self.viewing_levels();
        self.arrive_item(camera);
    }

    pub(super) fn viewing_levels(&self) -> PropLevels {
        let view = self.stage.lock().view_placement();
        let fov = PropSetting::Fov.range();
        PropLevels {
            fov: view.fov().to_degrees().clamp(*fov.start(), *fov.end()),
            ..PropLevels::default()
        }
        .placed_at(view.placement())
    }

    pub(crate) fn add_board(&mut self) {
        self.arrive_builtin(
            BuiltinModel::Board(Board::default()),
            &wording::board_name(),
            PropLevels::default(),
        );
    }

    pub(super) fn arrive_item(&mut self, prop: Prop) {
        let subject = Subject::Item(prop.id);
        self.replace(subject, Some(SubjectMotion::Prop(Arc::new(prop))));
        self.subject = Some(subject);
        self.timeline.pick(FxHashSet::default());
        self.refresh();
    }

    pub(super) fn queue(&mut self, arriving: Arriving, placement: Placement) {
        if arriving.is_empty() {
            return;
        }
        self.loading.queue.push_back(Batch {
            arriving,
            placement,
            asked: None,
        });
        self.next_load();
    }

    pub(super) fn sync_props(&mut self) {
        let (lacking, uploads): (Vec<(PropId, Arc<Model>)>, _) = {
            let mut stage = self.stage.lock();
            stage.set_props(self.cast.props());
            let lacking = self
                .cast
                .props()
                .map(|track| &track.prop)
                .filter(|prop| prop.kind.is_drawn())
                .filter(|prop| stage.lacks_prop(prop.id) && !self.preparing.contains(&prop.id))
                .map(|prop| (prop.id, Arc::clone(&prop.model)))
                .collect();
            (lacking, stage.uploads())
        };
        for (id, model) in lacking {
            self.preparing.insert(id);
            let uploads = uploads.clone();
            let prepared_model = Arc::clone(&model);
            spawn_blocking(
                move || Prepared::with_uploads(model, &UploadOptions::default(), uploads.as_ref()),
                move |animator: &mut Animator, prepared| {
                    animator.on_prop_prepared(id, &prepared_model, prepared);
                },
            );
        }
    }

    fn on_prop_prepared(&mut self, id: PropId, model: &Arc<Model>, prepared: Prepared) {
        self.preparing.remove(&id);
        let current = self
            .cast
            .props()
            .find(|track| track.prop.id == id)
            .map(|track| Arc::ptr_eq(&track.prop.model, model));
        match current {
            Some(true) => self.stage.lock().supply_prop(id, prepared),
            Some(false) => self.sync_props(),
            None => {}
        }
        skip_view();
    }

    pub(super) fn accept_prop(&mut self, mut prop: Prop, prepared: Prepared) {
        if prop.kind.attaches() {
            prop.name = self.cast.unique_item_name(&prop.name);
        }
        let subject = prop.role().subject();
        self.stage.lock().supply_prop(prop.id, prepared);
        self.replace(subject, Some(SubjectMotion::Prop(Arc::new(prop))));
        self.subject = Some(subject);
        self.timeline.pick(FxHashSet::default());
    }

    pub(super) fn land_prop_take(
        &mut self,
        role: PropRole,
        onto: &Arc<Take>,
        incoming: &Incoming<Take>,
        take: Arc<Take>,
    ) {
        let subject = role.subject();
        let Some(track) = self.cast.prop(subject) else {
            return;
        };
        let mut prop = (*track.prop).clone();
        prop.take = match Arc::ptr_eq(&prop.take, onto) {
            true => take,
            false => Arc::new(incoming.onto(&prop.take)),
        };
        self.replace(subject, Some(SubjectMotion::Prop(Arc::new(prop))));
    }

    pub(super) fn land_placement(&mut self, file: &str, kind: PropKind, record: PropRecord) {
        let subject = match kind {
            PropKind::Stage => self.cast.stage().map(|_| Subject::Stage),
            PropKind::Accessory | PropKind::Camera => self
                .subject
                .filter(|subject| matches!(subject, Subject::Item(_)))
                .filter(|subject| self.cast.prop(*subject).is_some()),
        };
        let Some(subject) = subject else {
            let rejection = match kind {
                PropKind::Stage => Rejection::NeedsStage,
                PropKind::Accessory | PropKind::Camera => Rejection::NeedsItem,
            };
            self.notice = Some(wording::rejection(file, &rejection));
            return;
        };
        let PropRecord { motion, take } = record;
        self.update::<Prop>(subject, |prop| {
            prop.motion = motion;
            prop.take = Arc::new(take);
        });
    }

    pub(crate) fn clear_prop_motion(&mut self, subject: Subject) {
        self.update::<Prop>(subject, |prop| {
            let mut cleared = PropMotion::default();
            cleared.levels = prop.motion.levels;
            cleared.anchor = prop.motion.anchor.clone();
            prop.motion = cleared;
            prop.take = Arc::default();
        });
    }

    pub(super) fn anchor_prop(
        &mut self,
        role: PropRole,
        anchor: Option<Holder>,
        frame: Option<u32>,
    ) {
        let Some(prop) = self.prop_of(role) else {
            return;
        };
        match frame {
            None if prop.motion.anchors().is_empty() => {
                self.update::<Prop>(role.subject(), |prop| prop.motion.anchor = anchor);
            }
            frame => self.lay_anchor(role, anchor, frame),
        }
    }

    fn lay_anchor(&mut self, role: PropRole, anchor: Option<Holder>, frame: Option<u32>) {
        let frame = frame.unwrap_or_else(|| self.transport.frame());
        self.lay(
            role.subject(),
            vec![Key::Anchor(AnchorKey { frame, anchor })],
        );
    }

    pub(crate) fn arrange(&mut self, role: PropRole, settings: &[(PropSetting, f32)]) {
        self.in_undo_group(|animator| {
            for (setting, value) in settings {
                let range = setting.range();
                animator.apply(role, *setting, value.clamp(*range.start(), *range.end()));
            }
        });
    }

    pub(super) fn register_prop(&mut self, role: PropRole, frame: u32) {
        let anchors = matches!(self.timeline.chosen_lane(), Some(Lane::Anchor));
        self.in_undo_group(|animator| {
            animator.register_settings(role, frame);
            if anchors {
                animator.key_anchor(role);
            }
        });
    }

    pub(crate) fn chosen_camera_item(&self) -> Option<PropId> {
        let Some(Subject::Item(id)) = self.subject else {
            return None;
        };
        self.cast
            .item(id)
            .filter(|track| track.prop.kind == PropKind::Camera)
            .map(|_| id)
    }

    pub(crate) fn can_look_through(&self) -> bool {
        self.chosen_camera_item().is_some() || self.stage.lock().looking_through().is_some()
    }

    pub(crate) fn toggle_look_through(&mut self) {
        let looking = self.stage.lock().looking_through();
        let wanted = match looking {
            Some(_) => None,
            None => self.chosen_camera_item(),
        };
        self.look_through(wanted);
    }
}

#[derive(Debug, Default)]
pub(super) struct ItemNaming {
    document: TextDocument,
    named: Option<(PropId, String)>,
}

impl Animator {
    pub(super) fn sync_item_naming(&mut self) {
        let chosen = match self.subject {
            Some(Subject::Item(id)) => self
                .cast
                .item(id)
                .map(|track| (id, track.prop.name.clone())),
            _ => None,
        };
        let naming = &mut self.item_naming;
        if naming.named != chosen {
            if let Some((_, name)) = &chosen {
                naming.document.set_text(name);
            }
            naming.named = chosen;
        }
    }

    fn forget_item_naming(&mut self) {
        self.item_naming.named = None;
        self.sync_item_naming();
    }

    pub(super) fn rename_prop(&mut self, role: PropRole, name: &str) {
        let Some(prop) = self.prop_of(role) else {
            return;
        };
        self.in_undo_group(|animator| {
            animator.update::<Prop>(role.subject(), |prop| name.clone_into(&mut prop.name));
            animator.rename_references(&prop.name, name);
        });
    }

    fn rename_references(&mut self, from: &str, to: &str) {
        let holding: Vec<Subject> = self
            .cast
            .items()
            .iter()
            .filter(|track| track.prop.motion.item_holders().any(|item| item == from))
            .map(|track| track.prop.role().subject())
            .collect();
        for subject in holding {
            self.update::<Prop>(subject, |prop| {
                prop.motion.rename_item(from, to);
            });
        }
        self.update::<CameraMotion>(Subject::Camera, |camera| {
            camera.rename_item(from, to);
        });
        let renamed =
            self.change_look(None, |look, library| look.rename_subject(library, from, to));
        if let Err(error) = renamed {
            self.look_failed(error);
        }
        let mut arrangement = (**self.cast.sound()).clone();
        if arrangement.rename_accessory(from, to) {
            let subject = self.subject.unwrap_or(Subject::Camera);
            self.commit_sound(subject, arrangement, None);
        }
    }
}

impl PropEditing for Animator {
    fn prop_of(&self, role: PropRole) -> Option<Arc<Prop>> {
        self.cast
            .prop(role.subject())
            .map(|track| Arc::clone(&track.prop))
    }

    fn item_naming(&self) -> &TextDocument {
        &self.item_naming.document
    }

    fn rename_item(&mut self, role: PropRole) {
        let Some(prop) = self.prop_of(role).filter(|_| role != PropRole::Stage) else {
            return;
        };
        let typed = self.item_naming.document.text();
        let name = typed.trim().to_owned();
        if name.is_empty() || name == prop.name {
            self.forget_item_naming();
            return;
        }
        if self.cast.item_named(&name).is_some() {
            self.notice = Some(wording::item_name_taken(&name));
            self.forget_item_naming();
            return;
        }
        self.history.seal();
        self.rename_prop(role, &name);
    }

    fn prop_value(&self, role: PropRole, prop: &Prop, setting: PropSetting) -> f32 {
        self.setting(role, prop, setting)
    }

    fn apply_prop(&mut self, role: PropRole, setting: PropSetting, value: f32) {
        self.apply(role, setting, value);
    }

    fn key_prop(&mut self, role: PropRole, setting: PropSetting) {
        self.key_setting(role, setting);
    }

    fn clear_prop(&mut self, role: PropRole, settings: &[PropSetting]) {
        self.clear_settings(role, settings);
    }

    fn attach_prop(&mut self, role: PropRole, anchor: Option<Holder>) {
        if let (PropRole::Item(id), Some(holder)) = (role, &anchor)
            && let Err(refusal) = self.cast.admits(id, holder)
        {
            self.notice = Some(wording::holder_refused(&refusal));
            return;
        }
        self.anchor_prop(role, anchor, None);
    }

    fn key_anchor(&mut self, role: PropRole) {
        let Some(prop) = self.prop_of(role) else {
            return;
        };
        let frame = self.transport.frame();
        let anchor = prop.motion.anchor_at(frame as f32).cloned();
        self.lay_anchor(role, anchor, None);
    }

    fn clear_anchor(&mut self, role: PropRole) {
        let Some(prop) = self.prop_of(role) else {
            return;
        };
        let ids: FxHashSet<KeyId> = prop
            .motion
            .anchors()
            .keys(&())
            .iter()
            .map(|key| KeyId::new(Lane::Anchor, key.frame))
            .collect();
        self.commit(role.subject(), Change::deleting(&prop, &ids));
    }

    fn resize_board(&mut self, role: PropRole, board: Board) {
        let builtin = BuiltinModel::Board(board);
        if builtin.validate().is_err() {
            return;
        }
        self.update::<Prop>(role.subject(), |prop| {
            if prop.builtin_model() != Some(&builtin) {
                *prop = prop.rebuilt(builtin);
            }
        });
    }

    fn looking_through(&self) -> Option<PropId> {
        self.stage.lock().looking_through()
    }

    fn look_through(&mut self, camera: Option<PropId>) {
        self.stage.lock().look_through(camera);
    }
}
