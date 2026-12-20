use std::sync::Arc;

use files_open::Applications;
use rikka_sync::Mutex;
use rikka_worker::Ahead;
use rikka_xdg::{MimeApps, Watch};

type Loaded = Arc<Mutex<Option<Arc<Applications>>>>;

#[derive(Debug)]
pub(crate) struct Programs {
    loaded: Loaded,
    preloading: Mutex<Option<Ahead<Arc<Applications>>>>,
    _watch: Option<Watch>,
}

impl Programs {
    pub(crate) fn start() -> Self {
        let loaded: Loaded = Arc::default();
        let preloading = Ahead::start(
            "rikka-files-applications",
            || Arc::new(Applications::load()),
        );
        let watch = MimeApps::session().and_then(|apps| {
            apps.watch(reloading(&loaded))
                .inspect_err(
                    |error| tracing::warn!(%error, "cannot watch application associations"),
                )
                .ok()
        });
        Self {
            loaded,
            preloading: Mutex::new(Some(preloading)),
            _watch: watch,
        }
    }

    pub(crate) fn applications(&self) -> Arc<Applications> {
        if let Some(loaded) = self.loaded.lock().as_ref() {
            return Arc::clone(loaded);
        }
        let preloaded = self.preloading.lock().take();
        let fresh = match preloaded {
            Some(preloading) => preloading.join(),
            None => Arc::new(Applications::load()),
        };
        Arc::clone(self.loaded.lock().get_or_insert(fresh))
    }
}

fn reloading(loaded: &Loaded) -> impl Fn() + Send + 'static {
    let loaded = Arc::clone(loaded);
    move || {
        let fresh = Arc::new(Applications::load());
        *loaded.lock() = Some(fresh);
    }
}
