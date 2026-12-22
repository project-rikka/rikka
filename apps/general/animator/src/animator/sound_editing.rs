use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use animator_cast::{Cast, Subject};
use animator_edit::{Key, KeyKind};
use animator_sheet::Lane;
use animator_sound::{
    Applied, Arrangement, ClipBoard, ClipId, SoundEdit, SoundKey, SoundLevels, SoundSetting,
    SoundTrack, TrackId,
};
use animator_sound_editor::{SoundBoard, SoundEditing, VolumeEdit};
use animator_stage::{Drafts, Unkeyed};
use animator_timeline::Timeline;
use animator_track::Tracks;
use animator_transport::{Probe, Transport};
use animator_viewport::SpeakerMark;
use rikka_app::prelude::*;
use rikka_model::mmd::VmdCurve;
use rikka_ui::{DragOffer, StateAccess};

use crate::animator::Animator;
use crate::animator::clipboard::Clipboard;
use crate::animator::edit::Edit;
use crate::animator::settings::SettingSubject;
use crate::animator::subject_motion::SubjectMotion;
use crate::arrival::Rejection;
use crate::wording;

const TUNING: u64 = 0x534f_554e_4400_0000;
const LEVELING: u64 = 0x534f_554e_4c00_0000;

impl SettingSubject for TrackId {
    type Motion = SoundTrack;
    type Setting = SoundSetting;
    type Value = f32;
    type Key = SoundKey;

    const KIND: KeyKind = KeyKind::Sound;

    fn subject(self) -> Subject {
        Subject::Sound(self)
    }

    fn tracks(motion: &SoundTrack) -> &Tracks<SoundKey> {
        motion.automation().tracks()
    }

    fn value_at(motion: &SoundTrack, setting: SoundSetting, frame: f32) -> f32 {
        motion.automation().value_at(setting, frame)
    }

    fn rest(motion: &mut SoundTrack, setting: SoundSetting, value: f32) {
        motion.automation_mut().levels.set(setting, value);
    }

    fn rows(motion: &SoundTrack) -> Vec<SoundSetting> {
        SoundSetting::ALL
            .iter()
            .copied()
            .filter(|setting| setting.applies_to(motion.placement()))
            .collect()
    }

    fn lane_setting(lane: &Lane) -> Option<SoundSetting> {
        match lane {
            Lane::Sound(setting) => Some(*setting),
            _ => None,
        }
    }

    fn key(setting: SoundSetting, frame: u32, value: f32, curve: VmdCurve) -> Key {
        Key::Sound(SoundKey {
            setting,
            frame,
            value,
            curve,
        })
    }

    fn curve_of(key: &SoundKey) -> VmdCurve {
        key.curve
    }

    fn held(drafts: &Drafts) -> &Unkeyed<Self, SoundSetting, f32> {
        &drafts.sound
    }

    fn held_mut(drafts: &mut Drafts) -> &mut Unkeyed<Self, SoundSetting, f32> {
        &mut drafts.sound
    }
}

impl Animator {
    pub(crate) fn sound_board(&self) -> &SoundBoard {
        &self.sound_board
    }

    pub(crate) fn chosen_track(&self) -> Option<TrackId> {
        match self.subject {
            Some(Subject::Sound(id)) => Some(id),
            _ => None,
        }
    }

    pub(crate) fn choose_track(&mut self, track: TrackId) {
        if self.cast.sound_track(track).is_none() || self.subject == Some(Subject::Sound(track)) {
            return;
        }
        self.choose_subject(Subject::Sound(track));
    }

    pub(super) fn put_sound_track(&mut self, id: TrackId, track: Option<Arc<SoundTrack>>) {
        let mut arrangement = (**self.cast.sound()).clone();
        let changed = match track {
            Some(track) => arrangement.replace_track((*track).clone()),
            None => arrangement.remove_track(id).map(drop),
        };
        if let Err(error) = changed {
            tracing::error!(%error, "sound track history is out of step");
            return;
        }
        self.cast.set_sound(Arc::new(arrangement));
    }

    pub(crate) fn change_sound(
        &mut self,
        edit: &SoundEdit,
        tuning: Option<u64>,
    ) -> Option<Applied> {
        let before = Arc::clone(self.cast.sound());
        let mut after = (*before).clone();
        let applied = match after.apply(edit) {
            Ok(applied) => applied,
            Err(error) => {
                self.notice = Some(Label::from(error.to_string()));
                return None;
            }
        };
        let subject = self.sound_subject(edit, &applied, &before);
        if !self.commit_sound(subject, after, tuning) {
            skip_view();
            return Some(applied);
        }
        if let Applied::Track(track) = applied {
            self.choose_track(track);
        }
        Some(applied)
    }

    fn sound_subject(&self, edit: &SoundEdit, applied: &Applied, before: &Arrangement) -> Subject {
        let edited = match edit {
            SoundEdit::RemoveTrack(track)
            | SoundEdit::MoveTrack { track, .. }
            | SoundEdit::RenameTrack { track, .. }
            | SoundEdit::Mute { track, .. }
            | SoundEdit::Solo { track, .. }
            | SoundEdit::Place { track, .. }
            | SoundEdit::AddClip { track, .. } => Some(*track),
            SoundEdit::MoveClips(moves) => moves.first().map(|moved| moved.track),
            SoundEdit::TrimClip { clip, .. }
            | SoundEdit::Fade { clip, .. }
            | SoundEdit::ClipGain { clip, .. } => before.clip(*clip).map(|(track, _)| track.id()),
            SoundEdit::SplitClips { clips, .. } | SoundEdit::RemoveClips(clips) => clips
                .first()
                .and_then(|clip| before.clip(*clip))
                .map(|(track, _)| track.id()),
            SoundEdit::PasteClips { track, .. } => *track,
            SoundEdit::AddTrack { .. } | SoundEdit::Render(_) => None,
        };
        let created = match applied {
            Applied::Track(track) => Some(*track),
            Applied::Done | Applied::Clip(_) | Applied::Clips(_) => None,
        };
        edited
            .or(created)
            .or(self.chosen_track())
            .or_else(|| before.tracks().first().map(|track| track.id()))
            .map_or(Subject::Camera, Subject::Sound)
    }

    pub(super) fn sync_sound_editor(&mut self) {
        let arrangement = self.cast.sound();
        if let Some(Subject::Sound(id)) = self.subject
            && arrangement.track(id).is_none()
        {
            self.subject = arrangement
                .tracks()
                .first()
                .map(|track| Subject::Sound(track.id()))
                .or_else(|| Some(self.cast.fallback()));
        }
        let picked = self.sound_board.picked();
        let kept: BTreeSet<ClipId> = picked
            .iter()
            .copied()
            .filter(|clip| arrangement.clip(*clip).is_some())
            .collect();
        if kept.len() != picked.len() {
            self.sound_board.pick(kept);
        }
        self.sync_speakers();
    }

    fn speaking(&self) -> impl Iterator<Item = (usize, &Arc<SoundTrack>)> {
        let shows = self.dock.shows_sound();
        let chosen = self.chosen_track();
        self.cast
            .sound()
            .tracks()
            .iter()
            .enumerate()
            .filter(move |(_, track)| {
                track.placement().is_spatial() && (shows || chosen == Some(track.id()))
            })
    }

    pub(super) fn sync_speakers(&mut self) {
        let speakers = self
            .speaking()
            .map(|(_, track)| Arc::clone(track))
            .collect();
        self.stage.lock().show_speakers(speakers);
    }

    pub(crate) fn speaker_marks(&self) -> Vec<SpeakerMark> {
        let sound = self.cast.sound();
        self.speaking()
            .map(|(index, track)| SpeakerMark {
                track: track.id(),
                name: track.name().to_owned(),
                tint: animator_ui::track_tint(index),
                audible: sound.is_audible(track),
            })
            .collect()
    }

    pub(super) fn held_media(&self) -> BTreeSet<PathBuf> {
        let mut held = BTreeSet::new();
        for edit in self.history.edits() {
            for forward in [false, true] {
                match edit {
                    Edit::Sound(pair) => held.extend(
                        pair.toward(forward)
                            .media()
                            .into_iter()
                            .map(Path::to_path_buf),
                    ),
                    Edit::Replaced(pair) => {
                        if let Some(SubjectMotion::Sound(track)) = pair.toward(forward) {
                            held.extend(
                                track.clips().iter().map(|clip| clip.media().to_path_buf()),
                            );
                        }
                    }
                    Edit::Keys(_)
                    | Edit::Mode(_)
                    | Edit::Cloth(_)
                    | Edit::Physics(_)
                    | Edit::Reference(_)
                    | Edit::Output(_) => {}
                }
            }
        }
        if let Some(Clipboard::Clips(board)) = &self.clipboard {
            held.extend(board.media().map(Path::to_path_buf));
        }
        held
    }

    fn picked_sound(&self) -> BTreeSet<ClipId> {
        self.sound_board
            .picked_in(self.cast.sound())
            .into_iter()
            .collect()
    }

    fn pick_sound(&mut self, clips: impl IntoIterator<Item = ClipId>) {
        let picked: BTreeSet<ClipId> = clips.into_iter().collect();
        if !picked.is_empty() {
            self.timeline.pick(Default::default());
        }
        self.sound_board.pick(picked);
    }

    pub(crate) fn copy_sound_picks(&mut self) {
        if let Some(board) = ClipBoard::copy(self.cast.sound(), &self.picked_sound()) {
            self.clipboard = Some(Clipboard::Clips(board));
        }
    }

    pub(crate) fn cut_sound_picks(&mut self) {
        self.copy_sound_picks();
        self.remove_sound_picks();
    }

    pub(crate) fn paste_sound_clips(&mut self) {
        let Some(Clipboard::Clips(board)) = &self.clipboard else {
            return;
        };
        let edit = SoundEdit::PasteClips {
            board: board.clone(),
            track: self.chosen_track(),
            at: animator_sound_editor::on_frame(f64::from(self.transport.time())),
        };
        self.lay_pasted(&edit);
    }

    pub(crate) fn duplicate_sound_picks(&mut self) {
        let Some(board) = ClipBoard::copy(self.cast.sound(), &self.picked_sound()) else {
            return;
        };
        let edit = SoundEdit::PasteClips {
            track: Some(board.top()),
            at: board.end(),
            board,
        };
        self.lay_pasted(&edit);
    }

    fn lay_pasted(&mut self, edit: &SoundEdit) {
        if let Some(Applied::Clips(pasted)) = self.change_sound(edit, None) {
            self.pick_sound(pasted);
        }
    }

    pub(crate) fn has_sound_picks(&self) -> bool {
        !self.sound_board.picked_in(self.cast.sound()).is_empty()
    }

    fn splittable(&self) -> Vec<ClipId> {
        let picked = self.sound_board.picked_in(self.cast.sound());
        if !picked.is_empty() {
            return picked;
        }
        let time = f64::from(self.transport.time());
        self.chosen_track()
            .and_then(|id| self.cast.sound_track(id))
            .and_then(|track| track.clip_at(time))
            .map(|clip| vec![clip.id()])
            .unwrap_or_default()
    }

    pub(crate) fn can_split_sound(&self) -> bool {
        !self.splittable().is_empty()
    }

    pub(crate) fn split_sound(&mut self) {
        let clips = self.splittable();
        if clips.is_empty() {
            return;
        }
        let time = animator_sound_editor::on_frame(f64::from(self.transport.time()));
        if let Some(Applied::Clips(tails)) =
            self.change_sound(&SoundEdit::SplitClips { clips, time }, None)
            && !tails.is_empty()
        {
            self.pick_sound(tails);
        }
    }

    pub(crate) fn remove_sound_picks(&mut self) {
        let picked = self.sound_board.picked_in(self.cast.sound());
        if picked.is_empty() {
            return;
        }
        self.sound_board.pick(Default::default());
        self.change_sound(&SoundEdit::RemoveClips(picked), None);
    }

    pub(super) fn clear_sound_keys(&mut self, id: TrackId) {
        self.update::<SoundTrack>(Subject::Sound(id), |track| {
            *track.automation_mut().tracks_mut() = Tracks::default();
        });
    }

    pub(crate) fn toggle_snapping(&mut self) {
        self.sound_board.toggle_snapping();
    }

    pub(crate) fn add_track(&mut self) {
        let name = wording::fresh_track_name(self.cast.sound().tracks().len());
        self.change_sound(&SoundEdit::AddTrack { name }, None);
    }

    pub(super) fn land_sound_track(&mut self, track: SoundTrack) {
        let mut after = (**self.cast.sound()).clone();
        let id = after.adopt_track(track);
        self.commit_sound(Subject::Sound(id), after, None);
        self.choose_track(id);
    }

    pub(crate) fn edit_volume(&mut self, id: TrackId, edit: &VolumeEdit) {
        let curve = self.fresh_curves().value(KeyKind::Sound);
        let Some(track) = self.cast.sound_track(id) else {
            return;
        };
        let mut after = (**track).clone();
        edit.apply(after.automation_mut(), curve);
        if after == **track {
            return;
        }
        if let VolumeEdit::Rest(_) = edit {
            self.stage
                .lock()
                .drafts_mut()
                .sound
                .clear(id, SoundSetting::Volume);
        }
        self.replace(
            Subject::Sound(id),
            Some(SubjectMotion::Sound(Arc::new(after))),
        );
    }

    pub(crate) fn draft_sound_levels(&mut self, id: TrackId, levels: &[(SoundSetting, f32)]) {
        let Some(Leveled { keyed, resting }) = self.leveled(id, levels) else {
            return;
        };
        for (setting, value) in &keyed {
            self.draft(id, *setting, *value);
        }
        let leveled = self.level_sound(id, &resting);
        if keyed.is_empty() && !leveled {
            skip_view();
        }
    }

    pub(crate) fn revert_sound_levels(&mut self, id: TrackId, levels: &[(SoundSetting, f32)]) {
        let Some(Leveled { keyed, resting }) = self.leveled(id, levels) else {
            return;
        };
        {
            let mut stage = self.stage.lock();
            let drafts = &mut stage.drafts_mut().sound;
            for (setting, _) in &keyed {
                drafts.clear(id, *setting);
            }
        }
        self.level_sound(id, &resting);
        self.history.seal();
    }

    fn leveled(&self, id: TrackId, levels: &[(SoundSetting, f32)]) -> Option<Leveled> {
        let keys = self.cast.sound_track(id)?.automation().tracks();
        let (keyed, resting) = levels
            .iter()
            .map(|(setting, value)| {
                let range = setting.range();
                (*setting, value.clamp(*range.start(), *range.end()))
            })
            .partition(|(setting, _)| !keys.keys(setting).is_empty());
        Some(Leveled { keyed, resting })
    }

    fn level_sound(&mut self, id: TrackId, levels: &[(SoundSetting, f32)]) -> bool {
        if levels.is_empty() {
            return false;
        }
        let mut after = (**self.cast.sound()).clone();
        let Ok(automation) = after.automation_mut(id) else {
            return false;
        };
        for (setting, value) in levels {
            automation.levels.set(*setting, *value);
        }
        self.commit_sound(
            Subject::Sound(id),
            after,
            Some(LEVELING | u64::from(id.number())),
        )
    }

    pub(crate) fn apply_sound_levels(&mut self, id: TrackId, levels: &[(SoundSetting, f32)]) {
        self.history.seal();
        self.in_undo_group(|animator| {
            for (setting, value) in levels {
                let range = setting.range();
                animator.apply(id, *setting, value.clamp(*range.start(), *range.end()));
            }
        });
    }

    fn place_sound_files(&mut self, paths: Vec<PathBuf>, at: Option<(TrackId, f64)>) {
        spawn_blocking(
            move || {
                paths
                    .into_iter()
                    .map(|path| {
                        let probed = animator_transport::probe(&path);
                        (path, probed)
                    })
                    .collect::<Vec<_>>()
            },
            move |animator: &mut Animator,
                  probed: Vec<(PathBuf, animator_transport::Result<Probe>)>| {
                animator.in_undo_group(|animator| {
                    let mut at = at;
                    for (path, probed) in probed {
                        match probed {
                            Ok(probe) => {
                                animator.add_sound_clip(path, probe.length, at);
                                at = at.map(|(track, start)| (track, start + probe.length));
                            }
                            Err(error) => {
                                let file = rikka_format::display_file_name(&path);
                                let rejection = Rejection::Unreadable(error.into());
                                animator.notice = Some(wording::rejection(&file, &rejection));
                            }
                        }
                    }
                });
            },
        );
    }
}

struct Leveled {
    keyed: Vec<(SoundSetting, f32)>,
    resting: Vec<(SoundSetting, f32)>,
}

impl SoundEditing for Animator {
    fn sound(&self) -> &Arc<Arrangement> {
        self.cast.sound()
    }

    fn cast(&self) -> &Cast {
        &self.cast
    }

    fn transport(&self) -> &Transport {
        &self.transport
    }

    fn timeline(&self) -> &Timeline {
        &self.timeline
    }

    fn sound_board(&self) -> &SoundBoard {
        &self.sound_board
    }

    fn chosen_track(&self) -> Option<TrackId> {
        Animator::chosen_track(self)
    }

    fn choose_track(&mut self, track: TrackId) {
        Animator::choose_track(self, track);
    }

    fn edit_sound(&mut self, edit: SoundEdit) {
        self.change_sound(&edit, None);
    }

    fn tune_sound(&mut self, edit: SoundEdit) {
        let key = match &edit {
            SoundEdit::ClipGain { clip, .. } | SoundEdit::Fade { clip, .. } => {
                TUNING | u64::from(clip.number())
            }
            _ => TUNING,
        };
        self.change_sound(&edit, Some(key));
    }

    fn edit_volume(&mut self, track: TrackId, edit: VolumeEdit) {
        Animator::edit_volume(self, track, &edit);
    }

    fn sound_level(&self, track: TrackId, setting: SoundSetting) -> f32 {
        let Some(motion) = self.cast.sound_track(track) else {
            return SoundLevels::default().get(setting);
        };
        self.setting(track, motion, setting)
    }

    fn draft_sound_levels(&mut self, track: TrackId, levels: &[(SoundSetting, f32)]) {
        Animator::draft_sound_levels(self, track, levels);
    }

    fn apply_sound_levels(&mut self, track: TrackId, levels: &[(SoundSetting, f32)]) {
        Animator::apply_sound_levels(self, track, levels);
    }

    fn key_sound_level(&mut self, track: TrackId, setting: SoundSetting) {
        self.key_setting(track, setting);
    }

    fn clear_sound_levels(&mut self, track: TrackId, settings: &[SoundSetting]) {
        self.clear_settings(track, settings);
    }

    fn add_sound_track(&mut self) {
        self.add_track();
    }

    fn drop_sounds(&mut self, offer: DragOffer, at: Option<(TrackId, f64)>) {
        let paths: Vec<PathBuf> = offer
            .uris()
            .iter()
            .filter_map(|uri| rikka_open::uri_to_path(uri))
            .collect();
        self.place_sound_files(paths, at);
    }

    fn split_sound_clips(&mut self) {
        self.split_sound();
    }

    fn remove_sound_clips(&mut self) {
        self.remove_sound_picks();
    }

    fn copy_sound_clips(&mut self) {
        self.copy_sound_picks();
    }

    fn cut_sound_clips(&mut self) {
        self.cut_sound_picks();
    }

    fn paste_sound_clips(&mut self) {
        Animator::paste_sound_clips(self);
    }

    fn duplicate_sound_clips(&mut self) {
        self.duplicate_sound_picks();
    }

    fn can_paste_sound_clips(&self) -> bool {
        matches!(self.clipboard, Some(Clipboard::Clips(_)))
    }
}

pub(crate) fn sound_editing<'a>(
    access: &'a mut StateAccess<'_>,
) -> Option<&'a mut (dyn SoundEditing + 'static)> {
    access
        .get::<Animator>()
        .map(|animator| animator as &mut (dyn SoundEditing + 'static))
}
