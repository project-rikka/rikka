use rikka_sync::Mutex;
use std::sync::Arc;

use rikka_tool::{ToolKit, ToolKitSet};

use super::Catalogue;

#[derive(Clone, Debug)]
pub struct Connection {
    wanted: Arc<Wanted>,
    catalogue: Arc<Catalogue>,
}

#[derive(Debug)]
pub(super) struct Wanted {
    shelf: ToolKitSet,
    kits: Mutex<Vec<String>>,
}

impl Connection {
    pub(super) fn new(catalogue: &Arc<Catalogue>) -> Connection {
        let wanted = Arc::new(Wanted {
            shelf: ToolKitSet::declared(),
            kits: Mutex::new(Vec::new()),
        });
        let mut state = catalogue.state();
        state.connections.retain(|known| known.strong_count() > 0);
        state.connections.push(Arc::downgrade(&wanted));
        drop(state);
        Connection {
            wanted,
            catalogue: Arc::clone(catalogue),
        }
    }

    #[must_use]
    pub fn shelf(&self) -> &ToolKitSet {
        &self.wanted.shelf
    }

    pub fn set_kits(&self, kits: impl IntoIterator<Item = impl Into<String>>) {
        let kits: Vec<String> = kits.into_iter().map(Into::into).collect();
        let state = self.catalogue.state();
        {
            let mut wanted = self.wanted.kits.lock();
            let unchanged = wanted.len() == kits.len()
                && wanted
                    .iter()
                    .zip(&kits)
                    .all(|(known, kit)| known.eq_ignore_ascii_case(kit));
            if unchanged {
                return;
            }
            *wanted = kits;
        }
        self.wanted.restock(&state.running_kits());
    }

    #[must_use]
    pub fn kit(&self, name: &str) -> Option<ToolKit> {
        self.wanted
            .shelf
            .kits()
            .iter()
            .find(|kit| kit.name().eq_ignore_ascii_case(name))
            .cloned()
    }
}

impl Wanted {
    pub(super) fn restock(&self, running: &[ToolKit]) {
        let wanted = self.kits.lock();
        self.shelf.replace(
            running
                .iter()
                .filter(|kit| {
                    wanted
                        .iter()
                        .any(|name| kit.name().eq_ignore_ascii_case(name))
                })
                .cloned(),
        );
    }
}
