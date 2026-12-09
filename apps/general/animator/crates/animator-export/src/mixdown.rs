use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;

use animator_sound::{Arrangement, PoseTrack, Poses, Source};
use animator_transport::{MIX_CHANNELS, MediaCache, Mixer, shipped_hrtf};

#[derive(Clone, Debug)]
pub struct Soundtrack {
    pub arrangement: Arc<Arrangement>,
    pub media: MediaCache,
}

impl Soundtrack {
    pub fn needs_stage(&self) -> bool {
        self.arrangement.is_spatial()
    }

    pub(crate) fn anchors(&self) -> Vec<Source> {
        self.arrangement.anchors()
    }
}

pub(crate) struct Mixdown {
    mixer: Mixer,
    poses: PoseTrack,
    samples: Vec<f32>,
    undecodable: Vec<PathBuf>,
}

impl Mixdown {
    pub(crate) fn open(soundtrack: &Soundtrack) -> Self {
        let mut mixer = Mixer::new(shipped_hrtf());
        mixer.set_arrangement(Arc::clone(&soundtrack.arrangement));
        let mut undecodable = Vec::new();
        for path in soundtrack.arrangement.media() {
            match soundtrack.media.wait(path) {
                Ok(media) => mixer.add_media(path, media),
                Err(reason) => {
                    tracing::warn!(%reason, path = %path.display(), "exporting without a sound");
                    undecodable.push(path.to_path_buf());
                }
            }
        }
        Self {
            mixer,
            poses: PoseTrack::new(),
            samples: Vec::new(),
            undecodable,
        }
    }

    pub(crate) fn hear(&mut self, poses: Poses) {
        self.poses.push(poses);
    }

    pub(crate) fn mix(&mut self, samples: Range<u64>) -> &[f32] {
        let length = (samples.end - samples.start) as usize * usize::from(MIX_CHANNELS);
        self.samples.resize(length, 0.0);
        self.mixer
            .render(samples.start, &self.poses, &mut self.samples);
        &self.samples
    }

    pub(crate) fn undecodable(&self) -> usize {
        self.undecodable.len()
    }
}
