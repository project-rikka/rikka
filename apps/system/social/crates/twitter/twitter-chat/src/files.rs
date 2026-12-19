use chacha20::ChaCha20;
use chacha20::cipher::{KeyIvInit, StreamCipher, StreamCipherSeek};
use poly1305::Poly1305;
use poly1305::universal_hash::KeyInit;
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

use crate::crypto::KEY_LENGTH;
use crate::error::{Error, Result};

const HEADER: usize = 24;
const NONCE_PREFIX: usize = 16;
const INONCE: usize = 8;
const COUNTER: usize = 4;
const MAC: usize = 16;
const ABYTES: usize = 1 + MAC;
const CHUNK: usize = 1024;
const BLOCK: usize = 64;
const TAG_REKEY: u8 = 0x02;
const TAG_FINAL: u8 = 0x03;

struct Stream {
    key: Zeroizing<[u8; KEY_LENGTH]>,
    nonce: [u8; COUNTER + INONCE],
}

impl Stream {
    fn new(key: &[u8; KEY_LENGTH], header: &[u8]) -> Stream {
        let prefix: [u8; NONCE_PREFIX] = header[..NONCE_PREFIX]
            .try_into()
            .expect("the header prefix has a fixed size");
        let derived = chacha20::hchacha::<chacha20::R20>(key.into(), &prefix.into());
        let mut nonce = [0u8; COUNTER + INONCE];
        nonce[0] = 1;
        nonce[COUNTER..].copy_from_slice(&header[NONCE_PREFIX..HEADER]);
        let mut stream_key = Zeroizing::new([0u8; KEY_LENGTH]);
        stream_key.copy_from_slice(&derived);
        Stream {
            key: stream_key,
            nonce,
        }
    }

    fn cipher(&self, block: u64) -> ChaCha20 {
        let mut cipher = ChaCha20::new((&*self.key).into(), (&self.nonce).into());
        cipher.seek(block * BLOCK as u64);
        cipher
    }

    fn pull(&mut self, chunk: &[u8]) -> Result<(Vec<u8>, u8)> {
        if chunk.len() < ABYTES {
            return Err(Error::Undecryptable("file chunk is too short"));
        }
        let length = chunk.len() - ABYTES;
        let mut poly_key = Zeroizing::new([0u8; 32]);
        self.cipher(0).apply_keystream(&mut poly_key[..]);
        let mut block = [0u8; BLOCK];
        block[0] = chunk[0];
        self.cipher(1).apply_keystream(&mut block);
        let tag = block[0];
        block[0] = chunk[0];
        let ciphertext = &chunk[1..1 + length];
        let stored = &chunk[1 + length..];
        let mut authenticated = Vec::with_capacity(BLOCK + length + 0x20);
        authenticated.extend_from_slice(&block);
        authenticated.extend_from_slice(ciphertext);
        authenticated.resize(authenticated.len() + length % 0x10, 0);
        authenticated.extend_from_slice(&0u64.to_le_bytes());
        authenticated.extend_from_slice(&((BLOCK + length) as u64).to_le_bytes());
        let mac = Poly1305::new_from_slice(&poly_key[..])
            .expect("poly1305 key has a fixed size")
            .compute_unpadded(&authenticated);
        if !bool::from(mac.as_slice().ct_eq(stored)) {
            return Err(Error::Undecryptable("file chunk authentication failed"));
        }
        let mut plaintext = ciphertext.to_vec();
        self.cipher(2).apply_keystream(&mut plaintext);
        for (inonce, mac) in self.nonce[COUNTER..].iter_mut().zip(mac.iter()) {
            *inonce ^= mac;
        }
        let counter = u32::from_le_bytes(self.nonce[..COUNTER].try_into().expect("four bytes"));
        let counter = counter.wrapping_add(1);
        self.nonce[..COUNTER].copy_from_slice(&counter.to_le_bytes());
        if tag & TAG_REKEY != 0 || counter == 0 {
            self.rekey();
        }
        Ok((plaintext, tag))
    }

    fn rekey(&mut self) {
        let mut material = Zeroizing::new([0u8; KEY_LENGTH + INONCE]);
        material[..KEY_LENGTH].copy_from_slice(&self.key[..]);
        material[KEY_LENGTH..].copy_from_slice(&self.nonce[COUNTER..]);
        self.cipher(0).apply_keystream(&mut material[..]);
        self.key.copy_from_slice(&material[..KEY_LENGTH]);
        self.nonce[COUNTER..].copy_from_slice(&material[KEY_LENGTH..]);
        self.nonce[..COUNTER].copy_from_slice(&1u32.to_le_bytes());
    }
}

pub fn decrypt_file(key: &[u8; KEY_LENGTH], encrypted: &[u8]) -> Result<Vec<u8>> {
    if encrypted.len() < HEADER {
        return Err(Error::Undecryptable("file is shorter than its header"));
    }
    let (header, mut rest) = encrypted.split_at(HEADER);
    let mut stream = Stream::new(key, header);
    let mut out = Vec::with_capacity(rest.len());
    while !rest.is_empty() {
        let take = rest.len().min(CHUNK + ABYTES);
        let (chunk, tail) = rest.split_at(take);
        let (plaintext, tag) = stream.pull(chunk)?;
        out.extend_from_slice(&plaintext);
        rest = tail;
        if tag == TAG_FINAL {
            return if rest.is_empty() {
                Ok(out)
            } else {
                Err(Error::Undecryptable("data follows the final file chunk"))
            };
        }
    }
    Err(Error::Undecryptable("file is truncated"))
}
