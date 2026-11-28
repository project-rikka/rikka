use std::sync::LazyLock;

use google_locker::{Keyfile, LockerKey, Metadata, Opener, Sealer};

pub(crate) const PASSPHRASE: &str = "correct horse battery staple";

static KEY: LazyLock<LockerKey> =
    LazyLock::new(|| Keyfile::create(PASSPHRASE).expect("a keyfile").1);

pub(crate) fn key() -> &'static LockerKey {
    &KEY
}

pub(crate) fn bytes(length: usize, seed: u32) -> Vec<u8> {
    let mut state = seed.wrapping_mul(2_654_435_761).wrapping_add(1);
    (0..length)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state.to_le_bytes()[0]
        })
        .collect()
}

pub(crate) fn sealed(key: &LockerKey, file_id: &str, metadata: &Metadata, plain: &[u8]) -> Vec<u8> {
    let mut sealer: Sealer = key.seal_file(file_id, metadata);
    let mut out = sealer.header().to_vec();
    for piece in plain.chunks(7919) {
        sealer
            .seal(piece, &mut out)
            .expect("a piece within the size");
    }
    sealer.finish(&mut out).expect("the whole file");
    out
}

pub(crate) fn opened(
    key: &LockerKey,
    file_id: &str,
    sealed: &[u8],
) -> google_locker::Result<(Metadata, Vec<u8>)> {
    let length = google_locker::header_length(sealed)?;
    let mut opener: Opener = key.open_file(file_id, &sealed[..length])?;
    let mut plain = Vec::new();
    for piece in sealed[length..].chunks(4099) {
        opener.open(piece, &mut plain)?;
    }
    let metadata = opener.metadata().clone();
    opener.finish()?;
    Ok((metadata, plain))
}
