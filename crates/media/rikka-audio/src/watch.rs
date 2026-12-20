use rikka_sync::Mutex;
use std::sync::Arc;
use std::time::Duration;

use rikka_audio_mix::{Listeners, VoiceShared};

use crate::handle::PlaybackHandle;

struct Watching {
    handle: PlaybackHandle,
    told: Duration,
    starving: bool,
}

type Telling = (Arc<VoiceShared>, fn(&Listeners));

#[derive(Default)]
pub(crate) struct Watched(Mutex<Vec<Watching>>);

impl Watched {
    pub(crate) fn add(&self, handle: PlaybackHandle) {
        let mut watching = self.0.lock();
        if watching
            .iter()
            .any(|known| Arc::ptr_eq(&known.handle.shared, &handle.shared))
        {
            return;
        }
        let told = handle.position();
        let starving = handle.is_starving();
        watching.push(Watching {
            handle,
            told,
            starving,
        });
    }

    pub(crate) fn report(&self) {
        let mut heard: Vec<Telling> = Vec::new();
        self.0.lock().retain_mut(|watching| {
            let listeners = watching.handle.shared.listeners();
            if listeners.has_finished() || !listeners.is_heard() {
                return false;
            }
            let shared = &watching.handle.shared;
            let starving = watching.handle.is_starving();
            if starving != watching.starving {
                watching.starving = starving;
                if starving {
                    heard.push((Arc::clone(shared), Listeners::waiting));
                } else if watching.handle.is_buffered() {
                    heard.push((Arc::clone(shared), Listeners::buffered));
                }
            }
            let position = watching.handle.position();
            if !watching.handle.is_paused() && position != watching.told {
                watching.told = position;
                heard.push((Arc::clone(shared), Listeners::progressed));
            }
            true
        });
        for (shared, tell) in heard {
            tell(shared.listeners());
        }
    }
}

impl std::fmt::Debug for Watched {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Watched")
            .field("watching", &self.0.lock().len())
            .finish()
    }
}
