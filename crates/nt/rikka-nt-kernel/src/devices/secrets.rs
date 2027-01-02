use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};

use rikka_nt_abi::NtStatus;
use rikka_nt_shared::Mutex;

use super::cng::{Cryptography, fill_random};
use super::{Control, Device, lending};
use crate::io::{Progress, Request};
use crate::parts::Parts;
use crate::process::Process;
use crate::session::Session;

mod code {
    pub(super) const CONNECT_AUTHORITY: u32 = 0x39_8000;
    pub(super) const RANDOM: u32 = 0x39_0004;
    pub(super) const RANDOM_AGAIN: u32 = 0x39_0008;
    pub(super) const ENCRYPT: u32 = 0x39_000e;
    pub(super) const DECRYPT: u32 = 0x39_0012;
    pub(super) const ENCRYPT_ACROSS_PROCESSES: u32 = 0x39_0016;
    pub(super) const DECRYPT_ACROSS_PROCESSES: u32 = 0x39_001a;
    pub(super) const ENCRYPT_FOR_LOGON: u32 = 0x39_001e;
    pub(super) const DECRYPT_FOR_LOGON: u32 = 0x39_0022;
    pub(super) const TAKE_CALLS: u32 = 0x39_006a;
}

const SYSTEM_PROCESS: u32 = 4;
const BLOCK_LEN: usize = 64;

fn key_stream(key: &[u32; 8], block: u32) -> [u8; BLOCK_LEN] {
    const CONSTANTS: [u32; 4] = [0x6170_7865, 0x3320_646e, 0x7962_2d32, 0x6b20_6574];
    const DOUBLE_ROUNDS: usize = 10;
    let mut start = [0; 16];
    start[..4].copy_from_slice(&CONSTANTS);
    start[4..12].copy_from_slice(key);
    start[12] = block;
    let mut state = start;
    let mut quarter = |a: usize, b: usize, c: usize, d: usize| {
        for (first, second, third, turn) in
            [(a, b, d, 16), (c, d, b, 12), (a, b, d, 8), (c, d, b, 7)]
        {
            state[first] = state[first].wrapping_add(state[second]);
            state[third] = (state[third] ^ state[first]).rotate_left(turn);
        }
    };
    for _ in 0..DOUBLE_ROUNDS {
        for (a, b, c, d) in [
            (0, 4, 8, 12),
            (1, 5, 9, 13),
            (2, 6, 10, 14),
            (3, 7, 11, 15),
            (0, 5, 10, 15),
            (1, 6, 11, 12),
            (2, 7, 8, 13),
            (3, 4, 9, 14),
        ] {
            quarter(a, b, c, d);
        }
    }
    let mut bytes = [0; BLOCK_LEN];
    for ((to, word), first) in bytes.as_chunks_mut().0.iter_mut().zip(state).zip(start) {
        *to = word.wrapping_add(first).to_le_bytes();
    }
    bytes
}

fn random_key() -> Result<[u32; 8], NtStatus> {
    let mut bytes = [0; 32];
    fill_random(&mut bytes)?;
    let mut key = [0; 8];
    for (word, bytes) in key.iter_mut().zip(bytes.as_chunks().0) {
        *word = u32::from_le_bytes(*bytes);
    }
    Ok(key)
}

#[derive(Debug, Default)]
pub(crate) struct SessionSecrets {
    key: Mutex<Option<[u32; 8]>>,
    authority: AtomicU32,
}

impl SessionSecrets {
    pub(super) fn is_authority(&self, process: &Process) -> bool {
        self.authority.load(Ordering::Acquire) == process.id()
    }

    fn connect_authority(&self, process: &Process) {
        if Parts::contains_caller() {
            self.authority.store(process.id(), Ordering::Release);
        }
    }

    fn key(&self) -> Result<[u32; 8], NtStatus> {
        let mut key = self.key.lock();
        match *key {
            Some(key) => Ok(key),
            None => {
                let made = random_key()?;
                *key = Some(made);
                Ok(made)
            }
        }
    }
}

fn process_key() -> Result<[u32; 8], NtStatus> {
    static KEY: OnceLock<[u32; 8]> = OnceLock::new();
    match KEY.get() {
        Some(key) => Ok(*key),
        None => {
            let made = random_key()?;
            Ok(*KEY.get_or_init(|| made))
        }
    }
}

fn hide(mut bytes: Vec<u8>, key: &[u32; 8]) -> Vec<u8> {
    for (block, part) in (0..).zip(bytes.chunks_mut(BLOCK_LEN)) {
        for (byte, hiding) in part.iter_mut().zip(key_stream(key, block)) {
            *byte ^= hiding;
        }
    }
    bytes
}

#[derive(Debug)]
pub(super) struct Secrets;

impl Device for Secrets {
    fn control(&self, call: Control, request: &Arc<Request>) -> Result<Progress, NtStatus> {
        match call.code {
            code::CONNECT_AUTHORITY => {
                let secrets = &Session::current().secrets;
                secrets.connect_authority(Process::current());
                Ok(Progress::done(SYSTEM_PROCESS.to_le_bytes().to_vec()))
            }
            code::RANDOM | code::RANDOM_AGAIN => {
                let mut bytes = vec![0; call.capacity];
                fill_random(&mut bytes)?;
                Ok(Progress::done(bytes))
            }
            code::ENCRYPT | code::DECRYPT => Ok(Progress::done(hide(call.input, &process_key()?))),
            code::ENCRYPT_ACROSS_PROCESSES
            | code::DECRYPT_ACROSS_PROCESSES
            | code::ENCRYPT_FOR_LOGON
            | code::DECRYPT_FOR_LOGON => {
                let key = Session::current().secrets.key()?;
                Ok(Progress::done(hide(call.input, &key)))
            }
            code::TAKE_CALLS => {
                request.defer();
                Ok(Progress::Pending)
            }
            _ => match lending::control(&call) {
                Some(answer) => answer,
                None => Cryptography.control(call, request),
            },
        }
    }
}
