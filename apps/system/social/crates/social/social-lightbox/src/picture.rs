use std::sync::Arc;

use rikka_app::prelude::*;

#[derive(Clone, Debug)]
pub struct Picture {
    pub(crate) key: String,
    pub(crate) full: Fetch<Arc<[u8]>>,
    pub(crate) preview: Option<Arc<[u8]>>,
    pub(crate) stated: Option<Size>,
    pub(crate) animated: bool,
}

impl Picture {
    #[must_use]
    pub fn new(key: impl Into<String>, full: Fetch<Arc<[u8]>>) -> Picture {
        Picture {
            key: key.into(),
            full,
            preview: None,
            stated: None,
            animated: false,
        }
    }

    #[must_use]
    pub fn preview(mut self, preview: Option<Arc<[u8]>>) -> Picture {
        self.preview = preview;
        self
    }

    #[must_use]
    pub fn stated(mut self, width: u32, height: u32) -> Picture {
        self.stated = (width > 0 && height > 0).then(|| Size::new(width as f32, height as f32));
        self
    }

    #[must_use]
    pub fn animated(mut self, animated: bool) -> Picture {
        self.animated = animated;
        self
    }

    pub(crate) fn bytes(&self) -> Option<Arc<[u8]>> {
        self.full.ready().cloned()
    }
}
