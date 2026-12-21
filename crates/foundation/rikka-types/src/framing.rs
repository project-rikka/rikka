/// Joins `parts` into one unambiguous byte string: each part follows its length as a big-endian `u64`.
///
/// Different part lists never produce the same bytes, which makes the result safe as
/// authenticated data or as input to a keyed hash.
#[must_use]
pub fn framed(parts: &[&[u8]]) -> Vec<u8> {
    let mut framed = Vec::with_capacity(parts.iter().map(|part| part.len() + 8).sum());
    for part in parts {
        framed.extend_from_slice(&(part.len() as u64).to_be_bytes());
        framed.extend_from_slice(part);
    }
    framed
}
