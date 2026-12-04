use std::path::PathBuf;
use std::sync::Arc;

use rikka_sync::Mutex;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    Undecodable { path: PathBuf, reason: String },
    BinauralUnavailable,
    Output(String),
}

pub type NoticeCallback = Arc<dyn Fn(Notice) + Send + Sync>;

#[derive(Clone, Default)]
pub(crate) struct Notices(Arc<Mutex<Option<NoticeCallback>>>);

impl Notices {
    pub(crate) fn set(&self, callback: NoticeCallback) {
        *self.0.lock() = Some(callback);
    }

    pub(crate) fn report(&self, notice: Notice) {
        let callback = self.0.lock().clone();
        match callback {
            Some(callback) => callback(notice),
            None => tracing::debug!(?notice, "sound notice without a listener"),
        }
    }
}
