use animator_inspector::MorphEditing;
use std::sync::Arc;

use animator_body::Panel;
use animator_cast::Subject;
use animator_edit::{Change, Key, KeyId, Keyed, closed, opened, scaled, thinned};
use animator_mmd_layout::{FrameWork, KeyRange, MmdControls, Shortcut};
use animator_sheet::{Lane, Sheet};
use rikka_input::Chord;
use rustc_hash::FxHashSet;

use super::{MmdDialog, Scaling};
use crate::animator::Animator;
use crate::animator::clipboard::Clipboard;
use crate::command::Command;
use crate::wording;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Column {
    Bones,
    Morphs,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Bones,
    Morphs,
    Switches,
    Camera,
    Light,
    Accessory,
}

pub(super) fn lane_ids(
    sheet: &Sheet,
    keep: impl Fn(&Lane) -> bool,
    frames: impl Fn(u32) -> bool,
) -> FxHashSet<KeyId> {
    let mut ids = FxHashSet::default();
    for group in sheet.groups() {
        if let Some(lane) = group.lane.as_ref().filter(|lane| keep(lane)) {
            ids.extend(
                group
                    .keys
                    .iter()
                    .filter(|frame| frames(**frame))
                    .map(|frame| KeyId::new(lane.clone(), *frame)),
            );
        }
        for track in group.tracks.iter().filter(|track| keep(&track.lane)) {
            ids.extend(
                track
                    .keys
                    .iter()
                    .filter(|frame| frames(**frame))
                    .map(|frame| KeyId::new(track.lane.clone(), *frame)),
            );
        }
    }
    ids
}

impl Animator {
    pub(super) fn rework(
        &mut self,
        subject: Subject,
        keep: impl Fn(&Lane) -> bool,
        rework: impl FnOnce(Vec<Key>) -> Vec<Key>,
    ) -> usize {
        let Some(motion) = self.motion_of(subject) else {
            return 0;
        };
        let ids = lane_ids(&self.cast.sheet(subject), keep, |_| true);
        let keys = motion.gather_keys(&ids);
        let before = keys.len();
        let reworked = rework(keys);
        let after = reworked.len();
        self.timeline.pick(FxHashSet::default());
        self.commit(subject, Change::replacing(&motion, &ids, reworked));
        before.saturating_sub(after)
    }

    fn column_reach(&self, column: Column) -> Option<(Subject, FxHashSet<Lane>)> {
        let subject = self.subject?;
        let chosen: FxHashSet<Lane> = self.timeline.chosen_lanes().into_iter().collect();
        match (subject, column) {
            (Subject::Figure(_), Column::Bones) => {
                let bones: FxHashSet<Lane> = chosen
                    .into_iter()
                    .filter(|lane| matches!(lane, Lane::Bone(_)))
                    .collect();
                Some((subject, bones))
            }
            (Subject::Figure(_), Column::Morphs) => {
                let morphs: FxHashSet<Lane> = chosen
                    .into_iter()
                    .filter(|lane| matches!(lane, Lane::Morph(_)))
                    .collect();
                Some((subject, morphs))
            }
            (_, Column::Bones) => Some((subject, self.subject_lanes(subject))),
            (_, Column::Morphs) => Some((Subject::Look, self.subject_lanes(Subject::Look))),
        }
    }

    fn subject_lanes(&self, subject: Subject) -> FxHashSet<Lane> {
        let sheet = self.cast.sheet(subject);
        sheet
            .groups()
            .iter()
            .flat_map(|group| group.lanes().cloned().collect::<Vec<Lane>>())
            .collect()
    }

    pub(crate) fn open_column(&mut self, column: Column) {
        let Some((subject, lanes)) = self.column_reach(column) else {
            return;
        };
        let at = self.transport.frame();
        self.rework(
            subject,
            |lane| lanes.contains(lane),
            |keys| opened(keys, at, 1),
        );
    }

    pub(crate) fn close_column(&mut self, column: Column) {
        let Some((subject, lanes)) = self.column_reach(column) else {
            return;
        };
        let at = self.transport.frame();
        self.rework(
            subject,
            |lane| lanes.contains(lane),
            |keys| closed(keys, at, 1),
        );
    }

    pub(crate) fn paste_elsewhere(&mut self) {
        let (Some(subject), Some(Clipboard::Keys(clip))) = (self.subject, &self.clipboard) else {
            return;
        };
        let Some(motion) = self.motion_of(subject) else {
            return;
        };
        let held = clip.laid_at(0);
        let picked = self.timeline.picked();
        let laid: Vec<Key> = picked
            .iter()
            .filter_map(|id| {
                held.iter()
                    .find(|key| key.id().lane == id.lane)
                    .map(|key| key.clone().with_frame(id.frame))
            })
            .collect();
        if laid.is_empty() {
            return;
        }
        self.commit(subject, Change::laying(&motion, laid));
        self.timeline.pick(picked);
    }

    pub(crate) fn drop_unused_keys(&mut self) {
        let Some(subject) = self.subject else {
            return;
        };
        let dropped = self.rework(subject, |_| true, thinned);
        self.notice = Some(wording::unused_dropped(dropped));
    }

    pub(crate) fn pick_kind(&mut self, kind: Kind) {
        let subject = match kind {
            Kind::Bones | Kind::Morphs | Kind::Switches => match self.subject {
                Some(subject @ Subject::Figure(_)) => subject,
                _ => return,
            },
            Kind::Camera => Subject::Camera,
            Kind::Light => Subject::Look,
            Kind::Accessory => match self.subject {
                Some(subject @ (Subject::Stage | Subject::Item(_))) => subject,
                _ => match self.cast.items().first() {
                    Some(track) => track.prop.role().subject(),
                    None => return,
                },
            },
        };
        if self.subject != Some(subject) {
            self.choose_subject(subject);
        }
        let keep = |lane: &Lane| match kind {
            Kind::Bones => matches!(lane, Lane::Bone(_)),
            Kind::Morphs => matches!(lane, Lane::Morph(_)),
            Kind::Switches => matches!(
                lane,
                Lane::Switches | Lane::OutsideParent(_) | Lane::Outfit(_)
            ),
            Kind::Camera | Kind::Light | Kind::Accessory => true,
        };
        let ids = lane_ids(&self.cast.sheet(subject), keep, |_| true);
        self.timeline.pick(ids);
    }

    pub(super) fn scale_frames(&mut self, scaling: Scaling) {
        let Some(subject) = self.subject else {
            return;
        };
        let figure = matches!(subject, Subject::Figure(_));
        let keep = |lane: &Lane| match lane {
            Lane::Bone(_) | Lane::Part(_) if figure => scaling.bones,
            Lane::Morph(_) if figure => scaling.morphs,
            Lane::Switches | Lane::OutsideParent(_) | Lane::Outfit(_) if figure => scaling.switches,
            _ => !figure,
        };
        self.rework(subject, keep, |keys| {
            scaled(keys, scaling.from, scaling.to, scaling.ratio)
        });
    }

    pub(super) fn morph_lanes_in(&self, panel: Panel) -> FxHashSet<Lane> {
        self.chosen_faces()
            .map(|faces| {
                faces
                    .morphs()
                    .iter()
                    .filter(|morph| morph.panel() == Some(panel))
                    .map(|morph| Lane::Morph(morph.name().to_owned()))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub(super) fn shift_lips(&mut self, by: i32) {
        let Some(subject @ Subject::Figure(_)) = self.subject else {
            return;
        };
        let lanes = self.morph_lanes_in(Panel::Mouth);
        self.rework(
            subject,
            |lane| lanes.contains(lane),
            |keys| {
                keys.into_iter()
                    .map(|key| {
                        let frame = (i64::from(key.frame()) + i64::from(by)).max(0) as u32;
                        key.with_frame(frame)
                    })
                    .collect()
            },
        );
    }

    pub(crate) fn drop_panel_keys(&mut self, panel: Panel) {
        let Some(subject @ Subject::Figure(_)) = self.subject else {
            return;
        };
        let lanes = self.morph_lanes_in(panel);
        self.rework(subject, |lane| lanes.contains(lane), |_| Vec::new());
    }

    fn range_lanes(&self, range: KeyRange) -> Box<dyn Fn(&Lane) -> bool> {
        let chosen: FxHashSet<Lane> = self.timeline.chosen_lanes().into_iter().collect();
        match range {
            KeyRange::All => Box::new(|_| true),
            KeyRange::Morphs => Box::new(|lane| matches!(lane, Lane::Morph(_))),
            KeyRange::Bones => Box::new(|lane| matches!(lane, Lane::Bone(_) | Lane::Part(_))),
            KeyRange::ChosenBones => Box::new(move |lane| {
                matches!(lane, Lane::Bone(_) | Lane::Part(_)) && chosen.contains(lane)
            }),
            KeyRange::ChosenMorphs => {
                Box::new(move |lane| matches!(lane, Lane::Morph(_)) && chosen.contains(lane))
            }
        }
    }
}

impl FrameWork for Animator {
    fn mmd(&self) -> &MmdControls {
        &self.mmd.controls
    }

    fn mmd_mut(&mut self) -> &mut MmdControls {
        &mut self.mmd.controls
    }

    fn heading(&self) -> String {
        self.subject
            .map(|subject| wording::subject(&self.cast, subject).to_string())
            .unwrap_or_default()
    }

    fn shortcut(&self, shortcut: Shortcut) -> Option<Chord> {
        Command::mmd_chord(shortcut)
    }

    fn camera_subjects(&self) -> Vec<String> {
        self.camera_stand()
            .into_iter()
            .map(|subject| wording::subject(&self.cast, subject).to_string())
            .collect()
    }

    fn camera_subject(&self) -> Option<usize> {
        let subject = self.subject?;
        self.camera_stand().iter().position(|held| *held == subject)
    }

    fn choose_camera_subject(&mut self, index: usize) {
        if let Some(subject) = self.camera_stand().get(index).copied() {
            self.choose_subject(subject);
        }
    }

    fn go_to(&mut self, frame: u32) {
        Animator::go_to(self, frame);
    }

    fn step(&mut self, frames: i64) {
        Animator::step(self, frames);
    }

    fn go_to_key(&mut self, forward: bool) {
        Animator::go_to_key(self, forward);
    }

    fn go_to_edge(&mut self, end: bool) {
        match end {
            true => self.go_to_end(),
            false => Animator::go_to(self, 0),
        }
    }

    fn can_undo(&self) -> bool {
        Animator::can_undo(self)
    }

    fn can_redo(&self) -> bool {
        Animator::can_redo(self)
    }

    fn undo(&mut self) {
        Animator::undo(self);
    }

    fn redo(&mut self) {
        Animator::redo(self);
    }

    fn show_now(&mut self) {
        self.timeline.follow(self.transport.frame());
    }

    fn pick_column(&mut self) {
        let Some(subject) = self.subject else {
            return;
        };
        let frame = self.transport.frame();
        let ids = lane_ids(&self.cast.sheet(subject), |_| true, |at| at == frame);
        self.timeline.pick(ids);
    }

    fn has_picks(&self) -> bool {
        Animator::has_picks(self)
    }

    fn can_paste_keys(&self) -> bool {
        Animator::can_paste_keys(self)
    }

    fn copy_keys(&mut self) {
        Animator::copy_keys(self);
    }

    fn paste_keys(&mut self, mirrored: bool) {
        match mirrored {
            false => Animator::paste_keys(self),
            true => self.paste_mirrored_keys(),
        }
    }

    fn delete_keys(&mut self) {
        Animator::delete_keys(self);
    }

    fn pick_range(&mut self, range: KeyRange, from: u32, to: u32) {
        let Some(subject) = self.subject else {
            return;
        };
        let keep = self.range_lanes(range);
        let ids = lane_ids(&self.cast.sheet(subject), keep, |frame| {
            (from..=to).contains(&frame)
        });
        self.timeline.pick(ids);
    }

    fn open_scaling(&mut self) {
        let picked = self.timeline.picked();
        let frames = picked.iter().map(|id| id.frame);
        let (from, to) = (
            frames.clone().min().unwrap_or(0),
            frames.max().unwrap_or(self.transport.last_frame()),
        );
        self.open_mmd_dialog(MmdDialog::Scaling(Scaling {
            from,
            to,
            ratio: 1.0,
            bones: true,
            morphs: true,
            switches: true,
        }));
    }
}

impl Animator {
    fn camera_stand(&self) -> Vec<Subject> {
        self.cast
            .subjects()
            .into_iter()
            .filter(|subject| !matches!(subject, Subject::Figure(_)))
            .collect()
    }

    fn paste_mirrored_keys(&mut self) {
        let figure = match self.subject {
            Some(Subject::Figure(id)) => self
                .cast
                .figure(id)
                .map(|figure| (Arc::clone(&figure.skeleton), Arc::clone(&figure.faces))),
            _ => None,
        };
        let exists = |name: &str| {
            figure.as_ref().is_none_or(|(skeleton, faces)| {
                skeleton.find(name).is_some() || faces.morph(name).is_some()
            })
        };
        self.paste_keys_with(|keys| animator_edit::mirrored(keys, exists));
    }
}
