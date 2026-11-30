use std::sync::Arc;

use rikka_types::Size;

#[derive(Clone)]
pub struct Logo {
    pub bytes: Arc<[u8]>,
    width: u32,
    height: u32,
}

impl Logo {
    pub(crate) fn decode(picture: Vec<u8>) -> Option<Logo> {
        let read = rikka_image::read(picture.as_slice()).probe().ok()?;

        Some(Logo {
            bytes: Arc::from(picture),
            width: read.width,
            height: read.height,
        })
    }

    #[must_use]
    pub fn size(&self) -> Size {
        Size::new(self.width as f32, self.height as f32)
    }

    #[must_use]
    pub fn is_same(&self, other: &Logo) -> bool {
        Arc::ptr_eq(&self.bytes, &other.bytes)
    }
}

impl std::fmt::Debug for Logo {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Logo")
            .field("width", &self.width)
            .field("height", &self.height)
            .finish_non_exhaustive()
    }
}
