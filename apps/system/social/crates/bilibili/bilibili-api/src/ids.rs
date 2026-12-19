use std::fmt;

use serde::{Deserialize, Serialize};

const XOR_CODE: u64 = 23_442_827_791_579;
const MASK_CODE: u64 = 2_251_799_813_685_247;
const MAX_AID: u64 = 1 << 51;
const ALPHABET: &[u8; 58] = b"FcwAPNKTMug3GV5Lj7EJnHpWsx4tb8haYeviqBz6rkCy12mUSDQX9RdoZf";
const BASE: u64 = 58;
const BVID_LENGTH: usize = 12;
const PREFIX: &str = "BV1";
const SWAPS: [(usize, usize); 2] = [(3, 9), (4, 7)];

macro_rules! numeric_id {
    ($name:ident) => {
        #[derive(
            Clone,
            Copy,
            Debug,
            Default,
            PartialEq,
            Eq,
            Hash,
            PartialOrd,
            Ord,
            Serialize,
            Deserialize,
        )]
        pub struct $name(u64);

        impl $name {
            #[must_use]
            pub const fn new(value: u64) -> $name {
                $name(value)
            }

            #[must_use]
            pub const fn get(self) -> u64 {
                self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(formatter, "{}", self.0)
            }
        }
    };
}

numeric_id!(Aid);
numeric_id!(Cid);
numeric_id!(Mid);
numeric_id!(RoomId);
numeric_id!(Rpid);
numeric_id!(FolderId);

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Bvid(String);

impl Bvid {
    #[must_use]
    pub fn parse(text: &str) -> Option<Bvid> {
        let text = text.trim();
        let rest = text.get(..2)?;
        if !rest.eq_ignore_ascii_case("BV") || text.len() != BVID_LENGTH {
            return None;
        }
        let body = &text[2..];
        if !body
            .bytes()
            .all(|byte| ALPHABET.contains(&byte) || byte == b'1')
        {
            return None;
        }
        Some(Bvid(format!("BV{body}")))
    }

    #[must_use]
    pub fn from_aid(aid: Aid) -> Bvid {
        let mut bytes = [b'0'; BVID_LENGTH];
        bytes[..3].copy_from_slice(PREFIX.as_bytes());
        let mut at = BVID_LENGTH - 1;
        let mut rest = (MAX_AID | aid.get()) ^ XOR_CODE;
        while rest > 0 && at >= 3 {
            bytes[at] = ALPHABET[(rest % BASE) as usize];
            rest /= BASE;
            at -= 1;
        }
        for (a, b) in SWAPS {
            bytes.swap(a, b);
        }
        Bvid(String::from_utf8_lossy(&bytes).into_owned())
    }

    #[must_use]
    pub fn to_aid(&self) -> Aid {
        let mut bytes: Vec<u8> = self.0.bytes().collect();
        for (a, b) in SWAPS {
            bytes.swap(a, b);
        }
        let value = bytes[3..].iter().fold(0u64, |value, byte| {
            let digit = ALPHABET.iter().position(|known| known == byte).unwrap_or(0) as u64;
            value.wrapping_mul(BASE).wrapping_add(digit)
        });
        Aid((value & MASK_CODE) ^ XOR_CODE)
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Bvid {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Thread {
    pub kind: u32,
    pub oid: u64,
}

impl Thread {
    pub const VIDEO: u32 = 1;
    pub const ARTICLE: u32 = 12;
    pub const DRAWING: u32 = 11;
    pub const DYNAMIC: u32 = 17;

    #[must_use]
    pub fn video(aid: Aid) -> Thread {
        Thread {
            kind: Thread::VIDEO,
            oid: aid.get(),
        }
    }
}
