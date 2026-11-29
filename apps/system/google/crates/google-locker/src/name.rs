use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chacha20poly1305::aead::{AeadInOut, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use rand::RngCore;
use zeroize::Zeroizing;

use crate::error::{Error, Result};
use crate::key::LockerKey;

const BLOCK: usize = 32;
const NONCE: usize = 24;
const TAG: usize = 16;
const END: u8 = 0x80;
const CONTEXT: &[u8] = b"RKLOCKER name";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement<'a> {
    pub item: &'a str,
    pub parent: &'a str,
}

impl LockerKey {
    #[must_use]
    pub fn seal_name(&self, at: Placement<'_>, name: &str) -> String {
        let mut sealed = Zeroizing::new(Vec::with_capacity(name.len() + BLOCK + TAG));
        sealed.extend_from_slice(name.as_bytes());
        sealed.push(END);
        let padded = sealed.len().next_multiple_of(BLOCK);
        sealed.resize(padded, 0);
        let mut nonce = [0; NONCE];
        rand::rng().fill_bytes(&mut nonce);
        XChaCha20Poly1305::new(self.names().into())
            .encrypt_in_place(&XNonce::from(nonce), &self.name_context(at), &mut *sealed)
            .expect("a file name fits one message");
        let mut encoded = Vec::with_capacity(NONCE + sealed.len());
        encoded.extend_from_slice(&nonce);
        encoded.extend_from_slice(&sealed);
        URL_SAFE_NO_PAD.encode(encoded)
    }

    pub fn open_name(&self, at: Placement<'_>, sealed: &str) -> Result<String> {
        let decoded = URL_SAFE_NO_PAD
            .decode(sealed)
            .map_err(|_| Error::Malformed("sealed name"))?;
        if decoded.len() < NONCE + BLOCK + TAG
            || !(decoded.len() - NONCE - TAG).is_multiple_of(BLOCK)
        {
            return Err(Error::Malformed("sealed name length"));
        }
        let (nonce, body) = decoded.split_at(NONCE);
        let nonce = XNonce::try_from(nonce).map_err(|_| Error::Malformed("sealed name"))?;
        let mut plain = Zeroizing::new(body.to_vec());
        XChaCha20Poly1305::new(self.names().into())
            .decrypt_in_place(&nonce, &self.name_context(at), &mut *plain)
            .map_err(|_| Error::Tampered)?;
        let end = plain
            .iter()
            .rposition(|byte| *byte != 0)
            .filter(|at| plain[*at] == END)
            .ok_or(Error::Malformed("sealed name padding"))?;
        plain.truncate(end);
        String::from_utf8(plain.to_vec()).map_err(|_| Error::Malformed("sealed name text"))
    }

    fn name_context(&self, at: Placement<'_>) -> Vec<u8> {
        let item = u32::try_from(at.item.len()).expect("an item id fits in u32");
        [
            CONTEXT,
            self.id().as_bytes(),
            &item.to_le_bytes(),
            at.item.as_bytes(),
            at.parent.as_bytes(),
        ]
        .concat()
    }
}
