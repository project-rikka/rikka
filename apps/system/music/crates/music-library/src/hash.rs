use rikka_types::Fnv1a;

const SEPARATOR: u8 = 0x1f;

pub(crate) fn stable_hash<'a>(parts: impl IntoIterator<Item = &'a str>) -> i64 {
    let hash = parts
        .into_iter()
        .fold(Fnv1a::new(), |hash, part| {
            hash.bytes(part.as_bytes()).byte(SEPARATOR)
        })
        .finish();
    i64::try_from(hash >> 1).unwrap_or(i64::MAX)
}
