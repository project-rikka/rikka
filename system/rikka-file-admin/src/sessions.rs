use std::collections::HashMap;
use std::sync::Arc;

use rikka_file_admin_protocol::{Refusal, session_path};
use rikka_sync::Mutex;
use zbus::names::OwnedUniqueName;
use zbus::zvariant::{ObjectPath, OwnedObjectPath};

#[derive(Clone, Debug, Default)]
pub(crate) struct Sessions(Arc<Mutex<Inner>>);

#[derive(Debug, Default)]
struct Inner {
    owners: HashMap<OwnedObjectPath, OwnedUniqueName>,
    opening: usize,
    next: u64,
}

impl Sessions {
    pub(crate) fn opening(&self) -> Opening {
        self.0.lock().opening += 1;
        Opening(self.clone())
    }

    pub(crate) fn admit(&self, owner: OwnedUniqueName) -> Result<OwnedObjectPath, Refusal> {
        let mut inner = self.0.lock();
        let number = inner.next;
        inner.next += 1;
        let path = OwnedObjectPath::try_from(session_path(number))
            .map_err(|error| Refusal::Failed(error.to_string()))?;
        inner.owners.insert(path.clone(), owner);
        Ok(path)
    }

    pub(crate) fn release(&self, path: &ObjectPath<'_>) {
        self.0
            .lock()
            .owners
            .retain(|known, _| known.as_ref() != *path);
    }

    pub(crate) fn owned_by(&self, owner: &str) -> Vec<OwnedObjectPath> {
        self.0
            .lock()
            .owners
            .iter()
            .filter(|(_, known)| known.as_str() == owner)
            .map(|(path, _)| path.clone())
            .collect()
    }

    pub(crate) fn is_idle(&self) -> bool {
        let inner = self.0.lock();
        inner.owners.is_empty() && inner.opening == 0
    }
}

#[derive(Debug)]
pub(crate) struct Opening(Sessions);

impl Drop for Opening {
    fn drop(&mut self) {
        self.0.0.lock().opening -= 1;
    }
}
