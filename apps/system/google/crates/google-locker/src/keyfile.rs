use std::ops::RangeInclusive;

use argon2::{Algorithm, Argon2, Params, Version};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chacha20poly1305::aead::{AeadInOut, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use rand::RngCore;
use rikka_file_format::JsonFormat;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::error::{Error, Result};
use crate::key::{KEY, LockerId, LockerKey, Secret};

pub const PASSPHRASE_LEAST: usize = 12;

const FORMAT: JsonFormat = JsonFormat::new("rikka-google-locker");
const MEMORY_KIB: u32 = 256 * 1024;
const PASSES: u32 = 3;
const LANES: u32 = 4;
const MEMORY_KIB_RANGE: RangeInclusive<u32> = 64 * 1024..=1024 * 1024;
const PASSES_RANGE: RangeInclusive<u32> = 1..=10;
const LANES_RANGE: RangeInclusive<u32> = 1..=16;
const SALT: usize = 16;
const NONCE: usize = 24;
const TAG: usize = 16;
const CONTEXT: &[u8] = b"RKLOCKER keyfile";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Keyfile {
    id: String,
    kdf: Kdf,
    key: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Kdf {
    memory_kib: u32,
    passes: u32,
    lanes: u32,
    salt: String,
}

impl Keyfile {
    pub fn create(passphrase: &str) -> Result<(Keyfile, LockerKey)> {
        let key = LockerKey::generate();
        let keyfile = Keyfile::wrap(&key, passphrase)?;
        Ok((keyfile, key))
    }

    pub fn decode(bytes: &[u8]) -> Result<Keyfile> {
        Ok(FORMAT.decode(bytes)?)
    }

    pub fn encode(&self) -> Result<String> {
        Ok(FORMAT.encode(self)?)
    }

    pub fn id(&self) -> Result<LockerId> {
        self.id.parse()
    }

    pub fn unlock(&self, passphrase: &str) -> Result<LockerKey> {
        let id = self.id()?;
        let salt = self.kdf.salt()?;
        let sealed = URL_SAFE_NO_PAD
            .decode(&self.key)
            .ok()
            .filter(|sealed| sealed.len() == NONCE + KEY + TAG)
            .ok_or(Error::Keyfile("wrapped key"))?;
        let (nonce, wrapped) = sealed.split_at(NONCE);
        let kek = self.kdf.derive(&normalized(passphrase), &salt)?;
        let mut root = Zeroizing::new(wrapped.to_vec());
        XChaCha20Poly1305::new((&*kek).into())
            .decrypt_in_place(
                &XNonce::try_from(nonce).map_err(|_| Error::Keyfile("wrapped key"))?,
                &self.kdf.context(&id, &salt),
                &mut *root,
            )
            .map_err(|_| Error::Refused)?;
        let mut key = Zeroizing::new([0; KEY]);
        key.copy_from_slice(&root);
        Ok(LockerKey::new(id, key))
    }

    pub fn rewrap(&self, key: &LockerKey, passphrase: &str) -> Result<Keyfile> {
        if self.id()? != key.id() {
            return Err(Error::Foreign);
        }
        Keyfile::wrap(key, passphrase)
    }

    fn wrap(key: &LockerKey, passphrase: &str) -> Result<Keyfile> {
        let normalized = normalized(passphrase);
        if normalized.chars().count() < PASSPHRASE_LEAST {
            return Err(Error::Short {
                least: PASSPHRASE_LEAST,
            });
        }
        let mut salt = [0; SALT];
        rand::rng().fill_bytes(&mut salt);
        let kdf = Kdf {
            memory_kib: MEMORY_KIB,
            passes: PASSES,
            lanes: LANES,
            salt: URL_SAFE_NO_PAD.encode(salt),
        };
        let kek = kdf.derive(&normalized, &salt)?;
        let mut nonce = [0; NONCE];
        rand::rng().fill_bytes(&mut nonce);
        let mut wrapped = Zeroizing::new(key.root().to_vec());
        XChaCha20Poly1305::new((&*kek).into())
            .encrypt_in_place(
                &XNonce::from(nonce),
                &kdf.context(&key.id(), &salt),
                &mut *wrapped,
            )
            .expect("a key fits one message");
        Ok(Keyfile {
            id: key.id().to_string(),
            kdf,
            key: URL_SAFE_NO_PAD.encode([&nonce[..], &wrapped].concat()),
        })
    }
}

impl Kdf {
    fn salt(&self) -> Result<[u8; SALT]> {
        URL_SAFE_NO_PAD
            .decode(&self.salt)
            .ok()
            .and_then(|salt| <[u8; SALT]>::try_from(salt).ok())
            .ok_or(Error::Keyfile("salt"))
    }

    fn derive(&self, normalized: &str, salt: &[u8; SALT]) -> Result<Secret> {
        let plausible = MEMORY_KIB_RANGE.contains(&self.memory_kib)
            && PASSES_RANGE.contains(&self.passes)
            && LANES_RANGE.contains(&self.lanes);
        if !plausible {
            return Err(Error::Keyfile("key derivation cost"));
        }
        let params = Params::new(self.memory_kib, self.passes, self.lanes, Some(KEY))
            .map_err(|_| Error::Keyfile("key derivation cost"))?;
        let mut kek = Zeroizing::new([0; KEY]);
        Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
            .hash_password_into(normalized.as_bytes(), salt, kek.as_mut_slice())
            .map_err(|_| Error::Keyfile("key derivation"))?;
        Ok(kek)
    }

    fn context(&self, id: &LockerId, salt: &[u8; SALT]) -> Vec<u8> {
        [
            CONTEXT,
            id.as_bytes(),
            &self.memory_kib.to_le_bytes(),
            &self.passes.to_le_bytes(),
            &self.lanes.to_le_bytes(),
            salt,
        ]
        .concat()
    }
}

fn normalized(passphrase: &str) -> Zeroizing<String> {
    Zeroizing::new(rikka_text_unicode::nfc(passphrase).into_owned())
}
