use blake2::Blake2s256;
use blake2::digest::Digest;
use chacha20poly1305::ChaCha20Poly1305;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use curve25519_dalek::montgomery::MontgomeryPoint;
use hkdf::SimpleHkdf;
use zeroize::Zeroizing;

use crate::error::{Error, Result};

const PROTOCOL_NAME: &[u8] = b"Noise_NK_25519_ChaChaPoly_BLAKE2s";
const HASH_LENGTH: usize = 32;
const KEY_LENGTH: usize = 32;

pub(crate) struct Handshake {
    ephemeral: Zeroizing<[u8; KEY_LENGTH]>,
    hash: [u8; HASH_LENGTH],
    chaining: Zeroizing<[u8; HASH_LENGTH]>,
}

pub(crate) struct Request {
    pub(crate) ephemeral_public: [u8; KEY_LENGTH],
    pub(crate) ciphertext: Vec<u8>,
}

pub(crate) struct Transport {
    inbound: CipherState,
    outbound: CipherState,
}

struct CipherState {
    cipher: ChaCha20Poly1305,
    nonce: u64,
}

fn mix_hash(hash: &[u8; HASH_LENGTH], data: &[u8]) -> [u8; HASH_LENGTH] {
    Blake2s256::new()
        .chain_update(hash)
        .chain_update(data)
        .finalize()
        .into()
}

fn hkdf_pair(
    salt: &[u8],
    ikm: &[u8],
) -> (Zeroizing<[u8; HASH_LENGTH]>, Zeroizing<[u8; HASH_LENGTH]>) {
    let mut okm = Zeroizing::new([0u8; HASH_LENGTH * 2]);
    SimpleHkdf::<Blake2s256>::new(Some(salt), ikm)
        .expand(&[], &mut okm[..])
        .expect("noise hkdf output has a fixed size");
    let mut first = Zeroizing::new([0u8; HASH_LENGTH]);
    let mut second = Zeroizing::new([0u8; HASH_LENGTH]);
    first.copy_from_slice(&okm[..HASH_LENGTH]);
    second.copy_from_slice(&okm[HASH_LENGTH..]);
    (first, second)
}

fn diffie_hellman(
    secret: &[u8; KEY_LENGTH],
    public: &[u8; KEY_LENGTH],
) -> Zeroizing<[u8; KEY_LENGTH]> {
    Zeroizing::new(MontgomeryPoint(*public).mul_clamped(*secret).to_bytes())
}

impl CipherState {
    fn new(key: &[u8; KEY_LENGTH]) -> CipherState {
        CipherState {
            cipher: ChaCha20Poly1305::new_from_slice(key).expect("chacha key has a fixed size"),
            nonce: 0,
        }
    }

    fn next_nonce(&mut self) -> chacha20poly1305::Nonce {
        let mut padded = [0u8; 12];
        padded[4..].copy_from_slice(&self.nonce.to_le_bytes());
        self.nonce += 1;
        chacha20poly1305::Nonce::from(padded)
    }

    fn encrypt(&mut self, message: &[u8], associated: &[u8]) -> Result<Vec<u8>> {
        let nonce = self.next_nonce();
        self.cipher
            .encrypt(
                &nonce,
                Payload {
                    msg: message,
                    aad: associated,
                },
            )
            .map_err(|_| Error::Crypto("noise encryption failed"))
    }

    fn decrypt(&mut self, message: &[u8], associated: &[u8]) -> Result<Vec<u8>> {
        let nonce = self.next_nonce();
        self.cipher
            .decrypt(
                &nonce,
                Payload {
                    msg: message,
                    aad: associated,
                },
            )
            .map_err(|_| Error::Crypto("noise decryption failed"))
    }
}

impl Handshake {
    pub(crate) fn start(
        server_static: &[u8; KEY_LENGTH],
        payload: &[u8],
    ) -> Result<(Handshake, Request)> {
        let mut ephemeral = Zeroizing::new([0u8; KEY_LENGTH]);
        rand::fill(&mut ephemeral[..]);
        Handshake::start_with(ephemeral, server_static, payload)
    }

    pub(crate) fn start_with(
        ephemeral: Zeroizing<[u8; KEY_LENGTH]>,
        server_static: &[u8; KEY_LENGTH],
        payload: &[u8],
    ) -> Result<(Handshake, Request)> {
        let ephemeral_public = MontgomeryPoint::mul_base_clamped(*ephemeral).to_bytes();
        let initial: [u8; HASH_LENGTH] = Blake2s256::digest(PROTOCOL_NAME).into();
        let mut hash = mix_hash(&initial, &[]);
        hash = mix_hash(&hash, server_static);
        hash = mix_hash(&hash, &ephemeral_public);
        let (chaining, key) = hkdf_pair(&initial, &diffie_hellman(&ephemeral, server_static)[..]);
        let ciphertext = CipherState::new(&key).encrypt(payload, &hash)?;
        hash = mix_hash(&hash, &ciphertext);
        Ok((
            Handshake {
                ephemeral,
                hash,
                chaining,
            },
            Request {
                ephemeral_public,
                ciphertext,
            },
        ))
    }

    pub(crate) fn finish(
        self,
        server_ephemeral: &[u8],
        ciphertext: &[u8],
    ) -> Result<(Transport, Vec<u8>)> {
        let server_ephemeral: [u8; KEY_LENGTH] = server_ephemeral
            .try_into()
            .map_err(|_| Error::Crypto("bad server ephemeral key"))?;
        let hash = mix_hash(&self.hash, &server_ephemeral);
        let (chaining, key) = hkdf_pair(
            &self.chaining[..],
            &diffie_hellman(&self.ephemeral, &server_ephemeral)[..],
        );
        let payload = CipherState::new(&key).decrypt(ciphertext, &hash)?;
        let (outbound, inbound) = hkdf_pair(&chaining[..], &[]);
        Ok((
            Transport {
                inbound: CipherState::new(&inbound),
                outbound: CipherState::new(&outbound),
            },
            payload,
        ))
    }
}

impl Transport {
    pub(crate) fn encrypt(&mut self, plaintext: &[u8]) -> Result<Vec<u8>> {
        self.outbound.encrypt(plaintext, &[])
    }

    pub(crate) fn decrypt(&mut self, ciphertext: &[u8]) -> Result<Vec<u8>> {
        self.inbound.decrypt(ciphertext, &[])
    }
}
