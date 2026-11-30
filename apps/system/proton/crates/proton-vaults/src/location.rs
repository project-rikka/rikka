use rikka_proton_pass::{FolderId, ShareId};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Location {
    pub share: ShareId,
    pub folder: Option<FolderId>,
}

impl Location {
    #[must_use]
    pub fn vault(share: ShareId) -> Location {
        Location {
            share,
            folder: None,
        }
    }

    #[must_use]
    pub fn folder(share: ShareId, folder: FolderId) -> Location {
        Location {
            share,
            folder: Some(folder),
        }
    }

    #[must_use]
    pub fn is_vault(&self) -> bool {
        self.folder.is_none()
    }
}
