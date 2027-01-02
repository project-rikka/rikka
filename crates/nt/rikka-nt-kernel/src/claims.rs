use rikka_nt_abi::{NtStatus, UnicodeString};

use crate::cpu::User;
use crate::objects::read_text;
use crate::text::to_utf16_bytes;

const VERSION: u16 = 1;
const HEADER_LEN: usize = 0x10;
const CLAIM_LEN: usize = 0x28;
const TEXT_LEN: usize = size_of::<UnicodeString>();
const COUNT_LIMIT: u32 = 1024;

mod kind {
    pub(super) const SIGNED: u16 = 1;
    pub(super) const UNSIGNED: u16 = 2;
    pub(super) const TEXT: u16 = 3;
    pub(super) const PROGRAM: u16 = 4;
    pub(super) const SID: u16 = 5;
    pub(super) const TRUTH: u16 = 6;
    pub(super) const BYTES: u16 = 0x10;
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Value {
    Number(u64),
    Text(String),
    Program(u64, String),
    Bytes(Vec<u8>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Claim {
    pub(crate) name: String,
    kind: u16,
    flags: u32,
    values: Vec<Value>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Claims(Vec<Claim>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Operation {
    Nothing,
    ReplaceAll,
    Add,
    Delete,
    Replace,
}

impl Operation {
    fn from_raw(raw: u32) -> Result<Self, NtStatus> {
        Ok(match raw {
            0 => Self::Nothing,
            1 => Self::ReplaceAll,
            2 => Self::Add,
            3 => Self::Delete,
            4 => Self::Replace,
            _ => return Err(NtStatus::INVALID_PARAMETER),
        })
    }
}

impl Value {
    fn len_of(kind: u16) -> Result<usize, NtStatus> {
        Ok(match kind {
            kind::SIGNED | kind::UNSIGNED | kind::TRUTH => 8,
            kind::TEXT | kind::SID | kind::BYTES => TEXT_LEN,
            kind::PROGRAM => 8 + TEXT_LEN,
            _ => return Err(NtStatus::INVALID_PARAMETER),
        })
    }

    fn read(kind: u16, at: User<u8>) -> Result<Self, NtStatus> {
        Ok(match kind {
            kind::TEXT => Self::Text(read_text(at.cast())?),
            kind::PROGRAM => {
                let name = read_text(at.byte_offset(8).cast())?;
                Self::Program(at.cast().read()?, name)
            }
            kind::SID | kind::BYTES => {
                let [address, len] = at.cast::<[u64; 2]>().read()?;
                let bytes = User::<u8>::new(address).read_all(len as u32 as usize)?;
                Self::Bytes(bytes)
            }
            _ => Self::Number(at.cast().read()?),
        })
    }
}

impl Claim {
    fn read(at: User<u8>) -> Result<Self, NtStatus> {
        let name = read_text(at.cast())?;
        let [kind, _] = at.byte_offset(0x10).cast::<[u16; 2]>().read()?;
        let [flags, count] = at.byte_offset(0x14).cast::<[u32; 2]>().read()?;
        let values = User::<u8>::new(at.byte_offset(0x20).cast::<u64>().read()?);
        if count > COUNT_LIMIT {
            return Err(NtStatus::INVALID_PARAMETER);
        }
        let len = Value::len_of(kind)?;
        let values =
            (0..count as usize).map(|index| Value::read(kind, values.byte_offset(index * len)));
        Ok(Self {
            name,
            kind,
            flags,
            values: values.collect::<Result<_, _>>()?,
        })
    }

    fn is_called(&self, name: &str) -> bool {
        self.name.eq_ignore_ascii_case(name)
    }
}

struct Writer {
    base: u64,
    bytes: Vec<u8>,
}

impl Writer {
    fn reserve(&mut self, len: usize) -> usize {
        let at = self.bytes.len().next_multiple_of(8);
        self.bytes.resize(at + len, 0);
        at
    }

    fn address(&self, at: usize) -> u64 {
        self.base + at as u64
    }

    fn put(&mut self, at: usize, bytes: &[u8]) {
        self.bytes[at..at + bytes.len()].copy_from_slice(bytes);
    }

    fn put_word(&mut self, at: usize, word: u64) {
        self.put(at, &word.to_le_bytes());
    }

    fn put_text(&mut self, at: usize, text: &str) {
        let bytes = to_utf16_bytes(text);
        let len = bytes.len() as u16;
        let place = self.reserve(bytes.len());
        self.put(place, &bytes);
        self.put(at, &len.to_le_bytes());
        self.put(at + 2, &len.to_le_bytes());
        self.put_word(at + 8, self.address(place));
    }

    fn put_value(&mut self, at: usize, value: &Value) {
        match value {
            Value::Number(number) => self.put_word(at, *number),
            Value::Text(text) => self.put_text(at, text),
            Value::Program(version, name) => {
                self.put_word(at, *version);
                self.put_text(at + 8, name);
            }
            Value::Bytes(bytes) => {
                let place = self.reserve(bytes.len());
                self.put(place, bytes);
                self.put_word(at, self.address(place));
                self.put_word(at + 8, bytes.len() as u64);
            }
        }
    }

    fn put_claim(&mut self, at: usize, claim: &Claim) -> Result<(), NtStatus> {
        self.put_text(at, &claim.name);
        self.put(at + 0x10, &claim.kind.to_le_bytes());
        self.put(at + 0x14, &claim.flags.to_le_bytes());
        self.put(at + 0x18, &(claim.values.len() as u32).to_le_bytes());
        let len = Value::len_of(claim.kind)?;
        let values = self.reserve(claim.values.len() * len);
        self.put_word(at + 0x20, self.address(values));
        for (index, value) in claim.values.iter().enumerate() {
            self.put_value(values + index * len, value);
        }
        Ok(())
    }
}

impl Claims {
    fn read(at: User<u8>) -> Result<Vec<Claim>, NtStatus> {
        let [version, _] = at.cast::<[u16; 2]>().read()?;
        let count = at.byte_offset(4).cast::<u32>().read()?;
        if version != VERSION || count > COUNT_LIMIT {
            return Err(NtStatus::INVALID_PARAMETER);
        }
        let list = User::<u8>::new(at.byte_offset(8).cast::<u64>().read()?);
        let claims =
            (0..count as usize).map(|index| Claim::read(list.byte_offset(index * CLAIM_LEN)));
        claims.collect()
    }

    pub(crate) fn to_bytes(&self, base: u64) -> Result<Vec<u8>, NtStatus> {
        let mut writer = Writer {
            base,
            bytes: vec![0; HEADER_LEN],
        };
        writer.put(0, &VERSION.to_le_bytes());
        writer.put(4, &(self.0.len() as u32).to_le_bytes());
        if self.0.is_empty() {
            return Ok(writer.bytes);
        }
        let list = writer.reserve(self.0.len() * CLAIM_LEN);
        writer.put_word(8, writer.address(list));
        for (index, claim) in self.0.iter().enumerate() {
            writer.put_claim(list + index * CLAIM_LEN, claim)?;
        }
        Ok(writer.bytes)
    }

    pub(crate) fn has(&self, name: &str) -> bool {
        self.0.iter().any(|claim| claim.is_called(name))
    }

    pub(crate) fn named(&self, names: &[String]) -> Self {
        let is_wanted = |claim: &&Claim| names.iter().any(|name| claim.is_called(name));
        Self(self.0.iter().filter(is_wanted).cloned().collect())
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn inherited(&self) -> Self {
        const STAYS_BEHIND: u32 = 1;
        let stays = |claim: &&Claim| claim.flags & STAYS_BEHIND == 0;
        Self(self.0.iter().filter(stays).cloned().collect())
    }

    pub(crate) fn changed(&self, change: User<u8>) -> Result<Self, NtStatus> {
        let [given, operations] = change.cast::<[u64; 2]>().read()?;
        let operations = User::<u32>::new(operations);
        let given = match User::new(given).given() {
            Some(given) => Self::read(given)?,
            None if Operation::from_raw(operations.read()?)? == Operation::ReplaceAll => Vec::new(),
            None => return Err(NtStatus::INVALID_PARAMETER),
        };
        let mut claims = self.clone();
        if given.is_empty() {
            claims.0.clear();
        }
        for (index, claim) in given.into_iter().enumerate() {
            claims.apply(
                Operation::from_raw(operations.at(index).read()?)?,
                claim,
                index,
            )?;
        }
        Ok(claims)
    }

    fn apply(&mut self, operation: Operation, claim: Claim, index: usize) -> Result<(), NtStatus> {
        let place = self.0.iter().position(|known| known.is_called(&claim.name));
        match (operation, place) {
            (Operation::Nothing, _) => {}
            (Operation::ReplaceAll, _) => {
                if index == 0 {
                    self.0.clear();
                }
                self.0.push(claim);
            }
            (Operation::Add, Some(place)) => {
                let known = &mut self.0[place];
                if known.kind != claim.kind {
                    return Err(NtStatus::INVALID_PARAMETER);
                }
                let is_new = |value: &Value| !known.values.contains(value);
                let added: Vec<_> = claim.values.into_iter().filter(is_new).collect();
                known.values.extend(added);
            }
            (Operation::Add | Operation::Replace, None) => self.0.push(claim),
            (Operation::Replace, Some(place)) => self.0[place] = claim,
            (Operation::Delete, None) => return Err(NtStatus::NOT_FOUND),
            (Operation::Delete, Some(place)) => {
                let known = &mut self.0[place];
                known.values.retain(|value| !claim.values.contains(value));
                if claim.values.is_empty() || known.values.is_empty() {
                    self.0.remove(place);
                }
            }
        }
        Ok(())
    }
}
