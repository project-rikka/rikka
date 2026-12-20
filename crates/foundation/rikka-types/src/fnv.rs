const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const PRIME: u64 = 0x0000_0100_0000_01b3;

/// The 64-bit FNV-1a hash of bytes fed in order, for stable non-cryptographic keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub struct Fnv1a(u64);

impl Fnv1a {
    pub const fn new() -> Fnv1a {
        Fnv1a(OFFSET)
    }

    pub const fn byte(self, byte: u8) -> Fnv1a {
        Fnv1a((self.0 ^ byte as u64).wrapping_mul(PRIME))
    }

    pub const fn bytes(mut self, bytes: &[u8]) -> Fnv1a {
        let mut at = 0;
        while at < bytes.len() {
            self = self.byte(bytes[at]);
            at += 1;
        }
        self
    }

    #[must_use]
    pub const fn finish(self) -> u64 {
        self.0
    }
}

impl Default for Fnv1a {
    fn default() -> Fnv1a {
        Fnv1a::new()
    }
}

/// The 64-bit FNV-1a hash of `bytes`.
#[must_use]
pub const fn fnv1a(bytes: &[u8]) -> u64 {
    Fnv1a::new().bytes(bytes).finish()
}
