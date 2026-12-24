use std::time::SystemTime;

const ACCESS_BITS: u32 = 0o777;

/// What a copy takes over from its original besides the contents.
///
/// Set-user-ID, set-group-ID and sticky bits are never part of it, since the copy may belong to
/// somebody else than the original.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attributes {
    mode: u32,
    modified: Option<SystemTime>,
}

impl Attributes {
    #[must_use]
    pub fn new(mode: u32, modified: Option<SystemTime>) -> Self {
        Self {
            mode: mode & ACCESS_BITS,
            modified,
        }
    }

    #[must_use]
    pub fn mode(self) -> u32 {
        self.mode
    }

    #[must_use]
    pub fn modified(self) -> Option<SystemTime> {
        self.modified
    }
}
