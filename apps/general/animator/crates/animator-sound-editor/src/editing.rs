use std::sync::Arc;

use animator_cast::Cast;
use animator_sound::{Arrangement, SoundEdit, SoundSetting, TrackId};
use animator_timeline::Timeline;
use animator_transport::Transport;
use rikka_ui::DragOffer;

use crate::board::SoundBoard;
use crate::gesture::VolumeEdit;

pub trait SoundEditing {
    fn sound(&self) -> &Arc<Arrangement>;
    fn cast(&self) -> &Cast;
    fn transport(&self) -> &Transport;
    fn timeline(&self) -> &Timeline;
    fn sound_board(&self) -> &SoundBoard;
    fn chosen_track(&self) -> Option<TrackId>;
    fn choose_track(&mut self, track: TrackId);
    fn edit_sound(&mut self, edit: SoundEdit);
    fn tune_sound(&mut self, edit: SoundEdit);
    fn edit_volume(&mut self, track: TrackId, edit: VolumeEdit);
    fn sound_level(&self, track: TrackId, setting: SoundSetting) -> f32;
    fn draft_sound_levels(&mut self, track: TrackId, levels: &[(SoundSetting, f32)]);
    fn apply_sound_levels(&mut self, track: TrackId, levels: &[(SoundSetting, f32)]);
    fn key_sound_level(&mut self, track: TrackId, setting: SoundSetting);
    fn clear_sound_levels(&mut self, track: TrackId, settings: &[SoundSetting]);
    fn add_sound_track(&mut self);
    fn drop_sounds(&mut self, offer: DragOffer, at: Option<(TrackId, f64)>);
    fn split_sound_clips(&mut self);
    fn remove_sound_clips(&mut self);
    fn copy_sound_clips(&mut self);
    fn cut_sound_clips(&mut self);
    fn paste_sound_clips(&mut self);
    fn duplicate_sound_clips(&mut self);
    fn can_paste_sound_clips(&self) -> bool;
}

pub type Desk<'a> = animator_ui::Desk<'a, dyn SoundEditing>;

pub type Reach = animator_ui::Reach<dyn SoundEditing>;
