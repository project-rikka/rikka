use std::fmt;
use std::sync::Arc;

use rikka_agent::{ToolKit, ToolKitSet};

const BETWEEN: &str = "\n\n";

type Write = dyn Fn(&ToolKit) -> Option<String> + Send + Sync;

#[derive(Clone)]
pub(crate) struct ConnectedNote {
    write: Arc<Write>,
}

impl ConnectedNote {
    pub(crate) fn new(
        write: impl Fn(&ToolKit) -> Option<String> + Send + Sync + 'static,
    ) -> ConnectedNote {
        ConnectedNote {
            write: Arc::new(write),
        }
    }

    pub(crate) fn write(&self, kit: &ToolKit) -> Option<String> {
        (self.write)(kit).filter(|note| !note.trim().is_empty())
    }

    pub(crate) fn restated(&self, jobs: Option<String>, connected: &ToolKitSet) -> Option<String> {
        let parts: Vec<String> = jobs
            .into_iter()
            .chain(connected.kits().iter().filter_map(|kit| self.write(kit)))
            .collect();
        (!parts.is_empty()).then(|| parts.join(BETWEEN))
    }
}

impl fmt::Debug for ConnectedNote {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ConnectedNote")
            .finish_non_exhaustive()
    }
}
