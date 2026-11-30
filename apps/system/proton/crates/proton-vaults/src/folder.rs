use rikka_proton_pass::{FolderId, PassFolder, ShareId};

use crate::location::Location;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    pub share: ShareId,
    pub id: FolderId,
    pub parent: Option<FolderId>,
    pub name: String,
}

impl Folder {
    #[must_use]
    pub fn from_pass(folder: &PassFolder) -> Folder {
        Folder {
            share: folder.share_id().clone(),
            id: folder.id().clone(),
            parent: folder.parent_id().cloned(),
            name: folder.name().to_owned(),
        }
    }

    #[must_use]
    pub fn location(&self) -> Location {
        Location::folder(self.share.clone(), self.id.clone())
    }

    #[must_use]
    pub fn parent_location(&self) -> Location {
        Location {
            share: self.share.clone(),
            folder: self.parent.clone(),
        }
    }
}
