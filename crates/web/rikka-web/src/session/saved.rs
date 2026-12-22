use std::sync::Arc;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SavedState {
    uri: String,
    bytes: Arc<[u8]>,
}

impl SavedState {
    #[must_use]
    pub fn new(bytes: impl Into<Arc<[u8]>>) -> SavedState {
        SavedState {
            uri: String::new(),
            bytes: bytes.into(),
        }
    }

    pub(crate) fn of_page(uri: String, bytes: Vec<u8>) -> SavedState {
        SavedState {
            uri,
            bytes: bytes.into(),
        }
    }

    #[must_use]
    pub fn uri(&self) -> &str {
        &self.uri
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    #[must_use]
    pub fn bytes(&self) -> Arc<[u8]> {
        Arc::clone(&self.bytes)
    }
}
