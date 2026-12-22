use std::path::PathBuf;
use std::sync::Arc;

use animator_cast::Subject;
use animator_sound::{Arrangement, SoundClip, TrackId};
use animator_transport::{Notice, Probe};
use rikka_app::prelude::*;
use rikka_model::mmd::FRAMES_PER_SECOND;

use super::Animator;
use super::edit::{Edit, Pair};
use crate::arrival::Rejection;
use crate::wording;

impl Animator {
    pub(crate) fn add_sound_clip(
        &mut self,
        path: PathBuf,
        length: f64,
        at: Option<(TrackId, f64)>,
    ) {
        let playhead = f64::from(self.transport.time());
        self.add_sound_clip_from(path, length, at, playhead);
    }

    pub(super) fn add_sound_clip_from(
        &mut self,
        path: PathBuf,
        length: f64,
        at: Option<(TrackId, f64)>,
        fresh: f64,
    ) {
        let mut arrangement = (**self.cast.sound()).clone();
        let (track, start) = match at {
            Some((track, start)) if arrangement.track(track).is_some() => (track, start),
            _ => (arrangement.add_track(wording::track_name(&path)), fresh),
        };
        let clip = SoundClip::new(path, length).with_start(start.max(0.0));
        if let Err(error) = arrangement.place_clip(track, clip) {
            self.notice = Some(Label::from(error.to_string()));
            return;
        }
        self.commit_sound(Subject::Sound(track), arrangement, None);
    }

    pub(crate) fn can_add_backdrop_sound(&self) -> bool {
        self.backdrop_video
            .as_ref()
            .is_some_and(|video| video.speed == 1.0)
    }

    pub(crate) fn add_backdrop_sound(&mut self) {
        let Some(video) = self
            .backdrop_video
            .clone()
            .filter(|video| video.speed == 1.0)
        else {
            return;
        };
        let path = PathBuf::from(video.file.as_str());
        let start = f64::from(video.start / FRAMES_PER_SECOND).max(0.0);
        spawn_blocking(
            {
                let path = path.clone();
                move || animator_transport::probe(&path)
            },
            move |animator: &mut Animator, probed: animator_transport::Result<Probe>| match probed {
                Ok(probe) => animator.add_sound_clip_from(path.clone(), probe.length, None, start),
                Err(error) => {
                    let file = rikka_format::display_file_name(&path);
                    let rejection = Rejection::Unreadable(error.into());
                    animator.notice = Some(wording::rejection(&file, &rejection));
                }
            },
        );
    }

    pub(super) fn commit_sound(
        &mut self,
        subject: Subject,
        after: Arrangement,
        gesture: Option<u64>,
    ) -> bool {
        let before = Arc::clone(self.cast.sound());
        if *before == after {
            return false;
        }
        let after = Arc::new(after);
        self.cast.set_sound(Arc::clone(&after));
        let change = Edit::Sound(Pair::new(before, after));
        match gesture {
            Some(gesture) => self
                .history
                .record_gesture(gesture, subject, change, Edit::merge),
            None => self.record(subject, change),
        }
        self.refresh();
        true
    }

    pub(super) fn restore_sound(&mut self, arrangement: Arc<Arrangement>) {
        self.cast.set_sound(arrangement);
        self.refresh();
    }

    pub(super) fn sync_sound(&mut self) {
        let position = self.history.position();
        if self.held_at != Some(position) {
            self.held_at = Some(position);
            self.transport.hold_media(self.held_media());
        }
        let sound = self.cast.sound();
        self.transport.set_arrangement(Arc::clone(sound));
        let anchors = sound.is_spatial().then(|| sound.anchors());
        self.stage.lock().listen(anchors);
    }

    pub(super) fn sound_end(&self) -> f32 {
        self.cast.sound().end() as f32
    }

    pub(crate) fn on_sound_notice(&mut self, notice: Notice) {
        self.notice = Some(match notice {
            Notice::Undecodable { path, reason } => tr!(
                "animator.transport.undecodable",
                file = wording::track_name(&path).as_str(),
                reason = reason.as_str()
            ),
            Notice::BinauralUnavailable => tr!("animator.transport.binaural_unavailable"),
            Notice::Output(reason) => {
                tr!("animator.transport.output_failed", reason = reason.as_str())
            }
        });
    }
}
