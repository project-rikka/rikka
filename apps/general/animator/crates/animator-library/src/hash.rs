use std::path::Path;

use rikka_types::Fnv1a;

pub(crate) struct Fnv(Fnv1a);

impl Fnv {
    pub(crate) fn new() -> Fnv {
        Fnv(Fnv1a::new())
    }

    pub(crate) fn bytes(self, bytes: &[u8]) -> Fnv {
        Fnv(self.0.bytes(bytes))
    }

    pub(crate) fn path(self, path: &Path) -> Fnv {
        let bytes = path.as_os_str().as_encoded_bytes();
        self.u64(bytes.len() as u64).bytes(bytes)
    }

    pub(crate) fn file(self, path: &Path, member: Option<&str>) -> Fnv {
        let hashed = self.path(path);
        match member {
            Some(member) => hashed.u64(member.len() as u64 + 1).bytes(member.as_bytes()),
            None => hashed.u64(0),
        }
    }

    pub(crate) fn u64(self, value: u64) -> Fnv {
        self.bytes(&value.to_le_bytes())
    }

    pub(crate) fn finish(self) -> u64 {
        self.0.finish()
    }
}
