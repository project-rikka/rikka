use crate::hex;

const VERSION_4: u8 = 0x40;
const VARIANT_RFC_4122: u8 = 0x80;

/// Sets the version and variant bits that make 16 random bytes a version 4 UUID.
pub fn mark_v4(bytes: &mut [u8; 16]) {
    bytes[6] = (bytes[6] & 0x0f) | VERSION_4;
    bytes[8] = (bytes[8] & 0x3f) | VARIANT_RFC_4122;
}

/// Formats 16 bytes as the canonical lowercase `8-4-4-4-12` text.
#[must_use]
pub fn encode(bytes: &[u8; 16]) -> String {
    let text = hex::encode(bytes);
    format!(
        "{}-{}-{}-{}-{}",
        &text[..8],
        &text[8..12],
        &text[12..16],
        &text[16..20],
        &text[20..],
    )
}

/// Turns 16 random bytes into a version 4 UUID in canonical text form.
#[must_use]
pub fn v4(mut random: [u8; 16]) -> String {
    mark_v4(&mut random);
    encode(&random)
}
