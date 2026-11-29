use std::fmt;

use aes_gcm::Aes256Gcm;
use aes_gcm::aead::{AeadInOut, KeyInit, Nonce, Tag};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use rand::RngCore;
use rikka_file_format::{BinaryFormat, Reader};
use zeroize::Zeroizing;

use crate::error::{Error, Result};
use crate::key::{KEY, LockerKey, Secret, derive};
use crate::metadata::Metadata;

pub const CHUNK: usize = 1 << 20;
pub const PREFIX: usize = BinaryFormat::HEADER_LEN + LENGTH;
pub const HEADER_LIMIT: usize = FIXED + METADATA_LIMIT;

const FORMAT: BinaryFormat = BinaryFormat::new("rikka-google-locker-file", *b"RKLOCKER");
const LENGTH: usize = 4;
const TAG: usize = 16;
const SALT: usize = 32;
const WRAP_NONCE: usize = 24;
const WRAPPED: usize = WRAP_NONCE + KEY + TAG;
const FIXED: usize = PREFIX + SALT + WRAPPED;
const METADATA_LIMIT: usize = 8 * 1024 * 1024;
const STREAM_NONCE: usize = 12;
const COUNTER_AT: usize = 3;
const WRAP_CONTEXT: &[u8] = b"RKLOCKER file key";
const METADATA: &[u8] = b"metadata";
const PAYLOAD: &[u8] = b"payload";

pub struct Sealer {
    header: Vec<u8>,
    payload: Aes256Gcm,
    size: u64,
    taken: u64,
    counter: u64,
    pending: Zeroizing<Vec<u8>>,
}

pub struct Opener {
    metadata: Metadata,
    payload: Aes256Gcm,
    opened: u64,
    counter: u64,
    pending: Vec<u8>,
    done: bool,
}

struct FileKeys {
    metadata: Secret,
    payload: Secret,
}

pub fn header_length(prefix: &[u8]) -> Result<usize> {
    let mut reader = Reader::new(prefix.get(..PREFIX).ok_or(Error::Truncated)?);
    FORMAT.read_header(&mut reader)?;
    let length =
        usize::try_from(reader.get::<u32>()?).map_err(|_| Error::Malformed("metadata length"))?;
    if !(TAG..=METADATA_LIMIT).contains(&length) {
        return Err(Error::Malformed("metadata length"));
    }
    Ok(FIXED + length)
}

#[must_use]
pub fn plain_length(header: usize, sealed: u64) -> Option<u64> {
    let payload = sealed.checked_sub(header as u64)?;
    let chunks = payload.div_ceil((CHUNK + TAG) as u64).max(1);
    let size = payload.checked_sub(chunks * TAG as u64)?;
    (payload_length(size) == payload).then_some(size)
}

fn payload_length(size: u64) -> u64 {
    size + size.div_ceil(CHUNK as u64).max(1) * TAG as u64
}

fn stream_nonce(counter: u64, last: bool) -> Nonce<Aes256Gcm> {
    let mut nonce = [0; STREAM_NONCE];
    nonce[COUNTER_AT..STREAM_NONCE - 1].copy_from_slice(&counter.to_be_bytes());
    nonce[STREAM_NONCE - 1] = u8::from(last);
    Nonce::<Aes256Gcm>::from(nonce)
}

impl FileKeys {
    fn derive(file_key: &[u8; KEY], salt: &[u8]) -> FileKeys {
        FileKeys {
            metadata: derive(file_key, salt, METADATA),
            payload: derive(file_key, salt, PAYLOAD),
        }
    }
}

impl LockerKey {
    #[must_use]
    pub fn seal_file(&self, file_id: &str, metadata: &Metadata) -> Sealer {
        let mut salt = [0; SALT];
        rand::rng().fill_bytes(&mut salt);
        let mut file_key = Zeroizing::new([0; KEY]);
        rand::rng().fill_bytes(file_key.as_mut_slice());
        let mut nonce = [0; WRAP_NONCE];
        rand::rng().fill_bytes(&mut nonce);
        let mut sealed_metadata = metadata.padded(TAG);
        let length = u32::try_from(sealed_metadata.len() + TAG).expect("metadata fits in u32");

        let mut header = Vec::with_capacity(FIXED + sealed_metadata.len() + TAG);
        header.extend_from_slice(&FORMAT.header());
        header.extend_from_slice(&length.to_le_bytes());
        header.extend_from_slice(&salt);
        let mut wrapped = Zeroizing::new(*file_key);
        let tag = XChaCha20Poly1305::new(self.files().into())
            .encrypt_inout_detached(
                &XNonce::from(nonce),
                &self.wrap_context(&header, file_id),
                wrapped.as_mut_slice().into(),
            )
            .expect("a file key fits one message");
        header.extend_from_slice(&nonce);
        header.extend_from_slice(wrapped.as_slice());
        header.extend_from_slice(&tag);

        let keys = FileKeys::derive(&file_key, &salt);
        let tag = Aes256Gcm::new((&*keys.metadata).into())
            .encrypt_inout_detached(
                &stream_nonce(0, true),
                &header,
                sealed_metadata.as_mut_slice().into(),
            )
            .expect("metadata fits one message");
        header.extend_from_slice(&sealed_metadata);
        header.extend_from_slice(&tag);

        Sealer {
            header,
            payload: Aes256Gcm::new((&*keys.payload).into()),
            size: metadata.size,
            taken: 0,
            counter: 0,
            pending: Zeroizing::new(Vec::new()),
        }
    }

    pub fn open_file(&self, file_id: &str, header: &[u8]) -> Result<Opener> {
        let length = header_length(header)?;
        if header.len() != length {
            return Err(Error::Malformed("header length"));
        }
        let (context, wrapping) = header[..FIXED].split_at(PREFIX + SALT);
        let (nonce, wrapped) = wrapping.split_at(WRAP_NONCE);
        let (wrapped, tag) = wrapped.split_at(KEY);
        let mut file_key = Zeroizing::new([0; KEY]);
        file_key.copy_from_slice(wrapped);
        XChaCha20Poly1305::new(self.files().into())
            .decrypt_inout_detached(
                &XNonce::try_from(nonce).map_err(|_| Error::Malformed("file key nonce"))?,
                &self.wrap_context(context, file_id),
                file_key.as_mut_slice().into(),
                &Tag::<XChaCha20Poly1305>::try_from(tag)
                    .map_err(|_| Error::Malformed("file key tag"))?,
            )
            .map_err(|_| Error::Tampered)?;

        let keys = FileKeys::derive(&file_key, &context[PREFIX..]);
        let (sealed, tag) = header[FIXED..].split_at(length - FIXED - TAG);
        let mut padded = Zeroizing::new(sealed.to_vec());
        Aes256Gcm::new((&*keys.metadata).into())
            .decrypt_inout_detached(
                &stream_nonce(0, true),
                &header[..FIXED],
                padded.as_mut_slice().into(),
                &Tag::<Aes256Gcm>::try_from(tag).map_err(|_| Error::Malformed("metadata tag"))?,
            )
            .map_err(|_| Error::Tampered)?;

        Ok(Opener {
            metadata: Metadata::unpadded(&padded)?,
            payload: Aes256Gcm::new((&*keys.payload).into()),
            opened: 0,
            counter: 0,
            pending: Vec::new(),
            done: false,
        })
    }

    fn wrap_context(&self, prefix: &[u8], file_id: &str) -> Vec<u8> {
        [
            &prefix[..PREFIX + SALT],
            WRAP_CONTEXT,
            self.id().as_bytes(),
            file_id.as_bytes(),
        ]
        .concat()
    }
}

impl fmt::Debug for Sealer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Sealer")
            .field("size", &self.size)
            .field("taken", &self.taken)
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for Opener {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Opener")
            .field("size", &self.metadata.size)
            .field("opened", &self.opened)
            .finish_non_exhaustive()
    }
}

impl Sealer {
    #[must_use]
    pub fn header(&self) -> &[u8] {
        &self.header
    }

    #[must_use]
    pub fn sealed_length(&self) -> u64 {
        self.header.len() as u64 + payload_length(self.size)
    }

    pub fn seal(&mut self, plain: &[u8], out: &mut Vec<u8>) -> Result<()> {
        let taken = self
            .taken
            .checked_add(plain.len() as u64)
            .filter(|taken| *taken <= self.size)
            .ok_or(Error::Length)?;
        self.taken = taken;
        self.pending.extend_from_slice(plain);
        while self.pending.len() >= CHUNK {
            let last = self.counter * CHUNK as u64 + CHUNK as u64 == self.size;
            self.emit(CHUNK, last, out);
        }
        if self.taken == self.size && !self.pending.is_empty() {
            self.emit(self.pending.len(), true, out);
        }
        Ok(())
    }

    pub fn finish(mut self, out: &mut Vec<u8>) -> Result<()> {
        if self.taken != self.size {
            return Err(Error::Length);
        }
        if self.size == 0 {
            self.emit(0, true, out);
        }
        Ok(())
    }

    fn emit(&mut self, length: usize, last: bool, out: &mut Vec<u8>) {
        let start = out.len();
        out.extend_from_slice(&self.pending[..length]);
        let tag = self
            .payload
            .encrypt_inout_detached(
                &stream_nonce(self.counter, last),
                &[],
                (&mut out[start..]).into(),
            )
            .expect("a chunk fits one message");
        out.extend_from_slice(&tag);
        self.pending.drain(..length);
        self.counter += 1;
    }
}

impl Opener {
    #[must_use]
    pub fn metadata(&self) -> &Metadata {
        &self.metadata
    }

    #[must_use]
    pub fn into_metadata(self) -> Metadata {
        self.metadata
    }

    pub fn open(&mut self, sealed: &[u8], out: &mut Vec<u8>) -> Result<()> {
        self.pending.extend_from_slice(sealed);
        loop {
            if self.done {
                return match self.pending.is_empty() {
                    true => Ok(()),
                    false => Err(Error::Overlong),
                };
            }
            let remaining = self.metadata.size - self.opened;
            let plain = usize::try_from(remaining.min(CHUNK as u64)).expect("a chunk fits usize");
            let sealed = plain + TAG;
            if self.pending.len() < sealed {
                return Ok(());
            }
            let last = remaining == plain as u64;
            let start = out.len();
            out.extend_from_slice(&self.pending[..plain]);
            let tag = Tag::<Aes256Gcm>::try_from(&self.pending[plain..sealed])
                .expect("the tag slice has the tag length");
            let opened = self.payload.decrypt_inout_detached(
                &stream_nonce(self.counter, last),
                &[],
                (&mut out[start..]).into(),
                &tag,
            );
            if opened.is_err() {
                out.truncate(start);
                return Err(Error::Tampered);
            }
            self.pending.drain(..sealed);
            self.counter += 1;
            self.opened += plain as u64;
            self.done = last;
        }
    }

    pub fn finish(self) -> Result<()> {
        match (self.done, self.pending.is_empty()) {
            (false, _) => Err(Error::Truncated),
            (true, false) => Err(Error::Overlong),
            (true, true) => Ok(()),
        }
    }
}
