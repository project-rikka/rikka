//! Binary glTF containers put together and taken apart by hand, so that tests can hold documents
//! no exporter would write.

const HEADER: usize = 12;
const CHUNK_HEADER: usize = 8;
const ALIGNMENT: usize = 4;

/// A container of `json` and, unless it is empty, `binary`.
#[must_use]
pub fn glb(json: &[u8], binary: &[u8]) -> Vec<u8> {
    let mut chunks = chunk(b"JSON", json, b' ');
    if !binary.is_empty() {
        chunks.extend(chunk(b"BIN\0", binary, 0));
    }
    let mut glb = b"glTF".to_vec();
    glb.extend(2_u32.to_le_bytes());
    glb.extend(size(HEADER + chunks.len()));
    glb.extend(chunks);
    glb
}

/// The JSON text and the binary chunk of a container that holds both.
#[must_use]
pub fn split(glb: &[u8]) -> (&str, &[u8]) {
    let (json, rest) = first_chunk(&glb[HEADER..]);
    let (binary, _) = first_chunk(rest);
    (std::str::from_utf8(json).expect("JSON is UTF-8"), binary)
}

fn chunk(kind: &[u8; 4], contents: &[u8], padding: u8) -> Vec<u8> {
    let length = contents.len().next_multiple_of(ALIGNMENT);
    let mut chunk = size(length).to_vec();
    chunk.extend(kind);
    chunk.extend(contents);
    chunk.resize(CHUNK_HEADER + length, padding);
    chunk
}

fn first_chunk(chunks: &[u8]) -> (&[u8], &[u8]) {
    let (length, rest) = chunks.split_first_chunk().expect("a chunk length");
    rest[CHUNK_HEADER - length.len()..].split_at(u32::from_le_bytes(*length) as usize)
}

fn size(length: usize) -> [u8; 4] {
    u32::try_from(length)
        .expect("a container below 4 GiB")
        .to_le_bytes()
}
