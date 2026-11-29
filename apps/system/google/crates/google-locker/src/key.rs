use std::fmt;
use std::str::FromStr;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hkdf::Hkdf;
use rand::RngCore;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use sha2::Sha256;
use zeroize::Zeroizing;

use crate::error::{Error, Result};

pub(crate) const KEY: usize = 32;
const ID: usize = 16;
const DOMAIN: &[u8] = b"rikka-google-locker ";
const NAMES: &[u8] = b"names";
const FILES: &[u8] = b"files";

pub(crate) type Secret = Zeroizing<[u8; KEY]>;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct LockerId([u8; ID]);

#[derive(Clone)]
pub struct LockerKey {
    id: LockerId,
    root: Secret,
    names: Secret,
    files: Secret,
}

#[derive(Serialize)]
struct Kept<'a> {
    id: String,
    key: &'a str,
}

#[derive(Deserialize)]
struct Recalled {
    id: String,
    key: String,
}

impl LockerId {
    pub(crate) fn generate() -> LockerId {
        let mut id = [0; ID];
        rand::rng().fill_bytes(&mut id);
        LockerId(id)
    }

    pub(crate) fn as_bytes(&self) -> &[u8; ID] {
        &self.0
    }
}

impl fmt::Display for LockerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&URL_SAFE_NO_PAD.encode(self.0))
    }
}

impl fmt::Debug for LockerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "LockerId({self})")
    }
}

impl FromStr for LockerId {
    type Err = Error;

    fn from_str(text: &str) -> Result<LockerId> {
        URL_SAFE_NO_PAD
            .decode(text)
            .ok()
            .and_then(|bytes| <[u8; ID]>::try_from(bytes).ok())
            .map(LockerId)
            .ok_or(Error::Malformed("encrypted folder id"))
    }
}

impl LockerKey {
    pub(crate) fn generate() -> LockerKey {
        let mut root = Zeroizing::new([0; KEY]);
        rand::rng().fill_bytes(root.as_mut_slice());
        LockerKey::new(LockerId::generate(), root)
    }

    pub(crate) fn new(id: LockerId, root: Secret) -> LockerKey {
        LockerKey {
            names: derive(root.as_slice(), id.as_bytes(), NAMES),
            files: derive(root.as_slice(), id.as_bytes(), FILES),
            id,
            root,
        }
    }

    #[must_use]
    pub fn id(&self) -> LockerId {
        self.id
    }

    pub(crate) fn root(&self) -> &[u8; KEY] {
        &self.root
    }

    pub(crate) fn names(&self) -> &[u8; KEY] {
        &self.names
    }

    pub(crate) fn files(&self) -> &[u8; KEY] {
        &self.files
    }
}

pub(crate) fn derive(secret: &[u8], salt: &[u8], purpose: &[u8]) -> Secret {
    let mut key = Zeroizing::new([0; KEY]);
    let info = [DOMAIN, purpose].concat();
    Hkdf::<Sha256>::new(Some(salt), secret)
        .expand(&info, key.as_mut_slice())
        .expect("32 bytes is a valid HKDF-SHA256 length");
    key
}

impl fmt::Debug for LockerKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LockerKey")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

impl Serialize for LockerKey {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let key = Zeroizing::new(URL_SAFE_NO_PAD.encode(self.root.as_slice()));
        Kept {
            id: self.id.to_string(),
            key: &key,
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for LockerKey {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<LockerKey, D::Error> {
        let recalled = Recalled::deserialize(deserializer)?;
        let key = Zeroizing::new(recalled.key);
        let id = recalled.id.parse().map_err(serde::de::Error::custom)?;
        let decoded = Zeroizing::new(
            URL_SAFE_NO_PAD
                .decode(key.as_bytes())
                .ok()
                .filter(|bytes| bytes.len() == KEY)
                .ok_or_else(|| serde::de::Error::custom("malformed encrypted folder key"))?,
        );
        let mut root = Zeroizing::new([0; KEY]);
        root.copy_from_slice(&decoded);
        Ok(LockerKey::new(id, root))
    }
}
