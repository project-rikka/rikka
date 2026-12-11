use std::path::PathBuf;
use std::sync::Arc;

use animator_cast::{SharedClock, Subject};
use animator_document::ReferenceVideo;
use animator_stage::{ReferenceOverlay, Traced};
use animator_viewport::Tracing;
use rikka_app::prelude::*;
use rikka_dialog::{Chooser, Filter};
use rikka_model::mmd::FRAMES_PER_SECOND;

use super::Animator;
use super::edit::{Edit, Pair};
use crate::wording;

const VIDEOS: [&str; 6] = [
    "video/mp4",
    "video/x-matroska",
    "video/webm",
    "video/quicktime",
    "video/x-msvideo",
    "video/x-m4v",
];
const SUBJECT: Subject = Subject::Camera;
const OPACITY: u64 = 0x5245_4600_4f50_0000;
const START: u64 = 0x5245_4600_5354_0000;
const SHORTEST_REACH: f32 = 30.0;
pub(crate) const OPACITY_STEP: f32 = 0.05;

#[derive(Debug)]
pub(crate) struct Referencing {
    video: Option<ReferenceVideo>,
    shown: bool,
    opacity: f32,
    overlay: ReferenceOverlay,
}

impl Referencing {
    pub(super) fn new(clock: SharedClock, sender: &Sender<Animator>) -> Self {
        let sender = sender.clone();
        let wake = Arc::new(move || {
            let _ =
                sender.send(|animator: &mut Animator| animator.stage.lock().watchers().repaint());
        });
        Self {
            video: None,
            shown: true,
            opacity: ReferenceVideo::OPACITY,
            overlay: ReferenceOverlay::new(clock, wake),
        }
    }

    pub(crate) fn video(&self) -> Option<&ReferenceVideo> {
        self.video.as_ref()
    }

    pub(crate) fn is_shown(&self) -> bool {
        self.shown && self.video.is_some()
    }

    fn adopt(&mut self, video: Option<ReferenceVideo>) {
        if let Some(video) = &video {
            self.opacity = video.opacity;
            self.overlay.trace(Traced {
                path: video.path.clone(),
                start: video.start,
            });
        }
        self.video = video;
        self.overlay.set_shown(self.is_shown());
    }
}

impl Animator {
    pub(crate) fn reference(&self) -> &Referencing {
        &self.reference
    }

    pub(crate) fn tracing(&self) -> Tracing {
        Tracing {
            overlay: self.reference.overlay.clone(),
            opacity: self.reference.opacity,
            shown: self.reference.is_shown(),
        }
    }

    pub(crate) fn choose_reference(&self) {
        let videos = VIDEOS.into_iter().fold(
            Filter::named(tr!("animator.reference.files").to_string()),
            Filter::mime_type,
        );
        let chooser = Chooser::open(tr!("animator.reference.title").to_string())
            .parent(window_identifier())
            .accept_label(tr!("animator.reference.accept").to_string())
            .filter(videos);
        self.run_chooser(chooser, |animator, paths| {
            if let Some(path) = paths.into_iter().next() {
                animator.reference_video(path);
            }
        });
    }

    fn reference_video(&mut self, path: PathBuf) {
        spawn_blocking(
            move || {
                let probed = rikka_video::probe(&path);
                (path, probed)
            },
            |animator: &mut Animator,
             (path, probed): (PathBuf, rikka_video::Result<rikka_video::VideoInfo>)| {
                if let Err(error) = probed {
                    animator.notice = Some(tr!(
                        "animator.reference.unreadable",
                        file = wording::file_name(&path).as_str(),
                        reason = error.to_string().as_str()
                    ));
                    return;
                }
                let kept = animator.reference.video.as_ref();
                let video = ReferenceVideo {
                    path,
                    start: kept.map_or(0.0, |video| video.start),
                    opacity: kept.map_or(ReferenceVideo::OPACITY, |video| video.opacity),
                };
                animator.reference.shown = true;
                animator.change_reference(Some(video), None);
            },
        );
    }

    pub(crate) fn toggle_reference(&mut self) {
        self.reference.shown = !self.reference.shown;
        let shown = self.reference.is_shown();
        self.reference.overlay.set_shown(shown);
    }

    pub(crate) fn clear_reference(&mut self) {
        self.change_reference(None, None);
    }

    pub(crate) fn set_reference_opacity(&mut self, opacity: f32) {
        let Some(video) = self.reference.video.clone() else {
            return;
        };
        let opacity = opacity.clamp(0.0, 1.0);
        self.change_reference(Some(ReferenceVideo { opacity, ..video }), Some(OPACITY));
    }

    pub(crate) fn set_reference_start(&mut self, frame: f32) {
        let Some(video) = self.reference.video.clone() else {
            return;
        };
        let start = f64::from(frame.round()) / f64::from(FRAMES_PER_SECOND);
        self.change_reference(Some(ReferenceVideo { start, ..video }), Some(START));
    }

    pub(crate) fn start_reference_here(&mut self) {
        let Some(video) = self.reference.video.clone() else {
            return;
        };
        let start = f64::from(self.transport.time());
        self.change_reference(Some(ReferenceVideo { start, ..video }), None);
    }

    pub(crate) fn reference_start_frame(&self) -> Option<f32> {
        let video = self.reference.video.as_ref()?;
        Some((video.start * f64::from(FRAMES_PER_SECOND)).round() as f32)
    }

    pub(crate) fn reference_reach(&self) -> f32 {
        let start = self.reference_start_frame().unwrap_or(0.0).abs();
        (self.transport.last_frame() as f32)
            .max(SHORTEST_REACH)
            .max(start)
    }

    fn change_reference(&mut self, after: Option<ReferenceVideo>, gesture: Option<u64>) {
        let before = self.reference.video.clone();
        if before == after {
            skip_view();
            return;
        }
        self.reference.adopt(after.clone());
        let change = Edit::Reference(Pair::new(before, after));
        match gesture {
            Some(gesture) => self
                .history
                .record_gesture(gesture, SUBJECT, change, Edit::merge),
            None => self.record(SUBJECT, change),
        }
    }

    pub(super) fn restore_reference(&mut self, video: Option<ReferenceVideo>) {
        self.reference.adopt(video);
    }

    pub(super) fn install_reference(&mut self, video: Option<ReferenceVideo>) {
        self.reference.shown = true;
        self.reference.adopt(video);
    }
}
