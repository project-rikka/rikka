use rikka_picture::Lease;
use rikka_renderer::{TextureId, Uploads};

#[derive(Debug, Default)]
pub(crate) struct RetiredTextures {
    commit: u64,
    waiting: Vec<Retired>,
}

#[derive(Debug)]
struct Retired {
    commit: u64,
    texture: TextureId,
    lease: Option<Lease>,
}

impl RetiredTextures {
    pub(crate) fn retire(&mut self, texture: TextureId, lease: Option<Lease>) {
        self.waiting.push(Retired {
            commit: self.commit,
            texture,
            lease,
        });
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }

    pub(crate) fn commits(&self) -> u64 {
        self.commit
    }

    pub(crate) fn committed(&mut self) {
        self.commit += 1;
    }

    pub(crate) fn destroy_before(&mut self, painted_from: Option<u64>, uploads: &Uploads) {
        let unused = |retired: &mut Retired| painted_from.is_none_or(|from| retired.commit < from);
        for retired in self.waiting.extract_if(.., unused) {
            uploads.destroy(retired.texture);
            if let Some(lease) = retired.lease {
                uploads.reclaimer().defer_drop(lease);
            }
        }
    }
}
