use aes_gcm::AesGcm;
use aes_gcm::aead::consts::U16;
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::aes::Aes128;
use hkdf::Hkdf;
use p256::ecdsa::signature::{Signer, Verifier};
use p256::ecdsa::{Signature, SigningKey, VerifyingKey};
use p256::elliptic_curve::sec1::ToSec1Point;
use p256::{PublicKey, SecretKey};
use poly1305::Poly1305;
use salsa20::XSalsa20;
use salsa20::cipher::{KeyIvInit, StreamCipher};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

use crate::error::{Error, Result};

pub(crate) const KEY_LENGTH: usize = 32;
const SEC1_LENGTH: usize = 65;
const SPKI_LENGTH: usize = 91;
const SPKI_HEADER: usize = SPKI_LENGTH - SEC1_LENGTH;
const SECRETBOX_NONCE: usize = 24;
const SECRETBOX_TAG: usize = 16;
const SECRETBOX_ZEROS: usize = 32;
const ECIES_KDF_LENGTH: usize = 32;
const ECIES_TAG: usize = 16;
const MESSAGE_KEY_SALT: &[u8] = b"xchat-message-key";
const ATTACHMENT_KEY_SALT: &[u8] = b"xchat-attachment-key";

type Aes128GcmLongNonce = AesGcm<Aes128, U16>;

pub(crate) type SymmetricKey = Zeroizing<[u8; KEY_LENGTH]>;

pub(crate) fn random_bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0u8; N];
    rand::fill(&mut bytes[..]);
    bytes
}

pub(crate) fn symmetric_key(bytes: &[u8]) -> Result<SymmetricKey> {
    let key: [u8; KEY_LENGTH] = bytes
        .try_into()
        .map_err(|_| Error::InvalidKey("a conversation key is 32 bytes"))?;
    Ok(Zeroizing::new(key))
}

pub fn seal(key: &[u8; KEY_LENGTH], plaintext: &[u8]) -> Vec<u8> {
    seal_with_nonce(key, &random_bytes::<SECRETBOX_NONCE>(), plaintext)
}

fn seal_with_nonce(
    key: &[u8; KEY_LENGTH],
    nonce: &[u8; SECRETBOX_NONCE],
    plaintext: &[u8],
) -> Vec<u8> {
    let mut buffer = Zeroizing::new(vec![0u8; SECRETBOX_ZEROS + plaintext.len()]);
    buffer[SECRETBOX_ZEROS..].copy_from_slice(plaintext);
    let mut stream =
        XSalsa20::new_from_slices(key, nonce).expect("secretbox key and nonce have fixed sizes");
    stream.apply_keystream(&mut buffer);
    let tag = Poly1305::new_from_slice(&buffer[..SECRETBOX_ZEROS])
        .expect("poly1305 key has a fixed size")
        .compute_unpadded(&buffer[SECRETBOX_ZEROS..]);
    let mut out = Vec::with_capacity(SECRETBOX_NONCE + SECRETBOX_TAG + plaintext.len());
    out.extend_from_slice(nonce);
    out.extend_from_slice(tag.as_slice());
    out.extend_from_slice(&buffer[SECRETBOX_ZEROS..]);
    out
}

pub fn open(key: &[u8; KEY_LENGTH], sealed: &[u8]) -> Result<Vec<u8>> {
    if sealed.len() < SECRETBOX_NONCE + SECRETBOX_TAG {
        return Err(Error::Undecryptable("sealed message is too short"));
    }
    let (nonce, rest) = sealed.split_at(SECRETBOX_NONCE);
    let (tag, ciphertext) = rest.split_at(SECRETBOX_TAG);
    let mut buffer = Zeroizing::new(vec![0u8; SECRETBOX_ZEROS + ciphertext.len()]);
    buffer[SECRETBOX_ZEROS..].copy_from_slice(ciphertext);
    let mut stream =
        XSalsa20::new_from_slices(key, nonce).map_err(|_| Error::Undecryptable("bad nonce"))?;
    let mut poly_key = Zeroizing::new([0u8; SECRETBOX_ZEROS]);
    stream.apply_keystream(&mut poly_key[..]);
    let expected = Poly1305::new_from_slice(&poly_key[..])
        .expect("poly1305 key has a fixed size")
        .compute_unpadded(ciphertext);
    if !bool::from(expected.as_slice().ct_eq(tag)) {
        return Err(Error::Undecryptable("message authentication failed"));
    }
    stream.apply_keystream(&mut buffer[SECRETBOX_ZEROS..]);
    Ok(buffer[SECRETBOX_ZEROS..].to_vec())
}

pub(crate) fn hkdf(ikm: &[u8], salt: &[u8], info: &[u8], length: usize) -> Zeroizing<Vec<u8>> {
    let salt = if salt.is_empty() {
        &[0u8; 32][..]
    } else {
        salt
    };
    let mut out = Zeroizing::new(vec![0u8; length]);
    Hkdf::<Sha256>::new(Some(salt), ikm)
        .expand(info, &mut out)
        .expect("hkdf output length is within bounds");
    out
}

pub fn message_key(
    conversation_key: &[u8; KEY_LENGTH],
    sender: &str,
    message_id: &str,
) -> SymmetricKey {
    let derived = hkdf(
        conversation_key,
        MESSAGE_KEY_SALT,
        format!("{sender}:{message_id}").as_bytes(),
        KEY_LENGTH,
    );
    symmetric_key(&derived).expect("hkdf yields 32 bytes")
}

pub fn attachment_key(message_key: &[u8; KEY_LENGTH], attachment_id: &str) -> SymmetricKey {
    let derived = hkdf(
        message_key,
        ATTACHMENT_KEY_SALT,
        attachment_id.as_bytes(),
        KEY_LENGTH,
    );
    symmetric_key(&derived).expect("hkdf yields 32 bytes")
}

fn x963_kdf(shared: &[u8], info: &[u8]) -> Zeroizing<[u8; ECIES_KDF_LENGTH]> {
    let mut hasher = Sha256::new();
    hasher.update(shared);
    hasher.update(1u32.to_be_bytes());
    hasher.update(info);
    let digest = hasher.finalize();
    let mut out = Zeroizing::new([0u8; ECIES_KDF_LENGTH]);
    out.copy_from_slice(&digest[..ECIES_KDF_LENGTH]);
    out
}

pub(crate) fn ecies_open(private_key: &SecretKey, sealed: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    if sealed.len() < SEC1_LENGTH + ECIES_TAG {
        return Err(Error::Undecryptable("wrapped key is too short"));
    }
    let (ephemeral, ciphertext) = sealed.split_at(SEC1_LENGTH);
    let peer = PublicKey::from_sec1_bytes(ephemeral)
        .map_err(|_| Error::InvalidKey("bad ephemeral key"))?;
    let shared = private_key.diffie_hellman(&peer);
    let derived = x963_kdf(shared.raw_secret_bytes(), ephemeral);
    let cipher =
        Aes128GcmLongNonce::new_from_slice(&derived[..16]).expect("aes-128 key is 16 bytes");
    let nonce = aes_gcm::aead::Nonce::<Aes128GcmLongNonce>::try_from(&derived[16..])
        .map_err(|_| Error::Undecryptable("bad nonce"))?;
    cipher
        .decrypt(&nonce, ciphertext)
        .map(Zeroizing::new)
        .map_err(|_| Error::Undecryptable("wrapped key authentication failed"))
}

pub(crate) fn ecies_seal(public_key: &PublicKey, plaintext: &[u8]) -> Result<Vec<u8>> {
    let ephemeral = loop {
        if let Ok(secret) = SecretKey::from_slice(&random_bytes::<32>()) {
            break secret;
        }
    };
    let ephemeral_public = ephemeral.public_key().to_sec1_point(false);
    let ephemeral_public = ephemeral_public.as_bytes();
    let shared = ephemeral.diffie_hellman(public_key);
    let derived = x963_kdf(shared.raw_secret_bytes(), ephemeral_public);
    let cipher =
        Aes128GcmLongNonce::new_from_slice(&derived[..16]).expect("aes-128 key is 16 bytes");
    let nonce = aes_gcm::aead::Nonce::<Aes128GcmLongNonce>::try_from(&derived[16..])
        .map_err(|_| Error::Undecryptable("bad nonce"))?;
    let sealed = cipher
        .encrypt(&nonce, plaintext)
        .map_err(|_| Error::Undecryptable("wrapping failed"))?;
    let mut out = Vec::with_capacity(SEC1_LENGTH + sealed.len());
    out.extend_from_slice(ephemeral_public);
    out.extend_from_slice(&sealed);
    Ok(out)
}

pub(crate) fn public_key(bytes: &[u8]) -> Result<PublicKey> {
    let sec1 = match bytes.len() {
        SPKI_LENGTH => &bytes[SPKI_HEADER..],
        _ => bytes,
    };
    PublicKey::from_sec1_bytes(sec1).map_err(|_| Error::InvalidKey("bad public key"))
}

pub(crate) fn sign(key: &SigningKey, payload: &str) -> [u8; 64] {
    let signature: Signature = key.sign(payload.as_bytes());
    let mut out = [0u8; 64];
    out.copy_from_slice(&signature.to_bytes());
    out
}

pub(crate) fn verify(public: &[u8], payload: &str, signature: &[u8]) -> Result<()> {
    let key = VerifyingKey::from(public_key(public)?);
    let signature = Signature::from_slice(signature).map_err(|_| Error::BadSignature)?;
    key.verify(payload.as_bytes(), &signature)
        .map_err(|_| Error::BadSignature)
}
