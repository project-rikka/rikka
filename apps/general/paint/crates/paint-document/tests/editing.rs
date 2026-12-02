use crate::support::*;
use paint_document::Error;

#[test]
fn oversized_document_is_rejected_early() {
    let mut header = b"8BPS\x00\x01\0\0\0\0\0\0\x00\x04".to_vec();
    header.extend_from_slice(&30_000_u32.to_be_bytes());
    header.extend_from_slice(&30_000_u32.to_be_bytes());
    header.extend_from_slice(&[0, 16, 0, 4]);
    let path = write_fixture("huge.psd", &header);

    assert!(matches!(
        Document::open(&path, &imaging()),
        Err(Error::TooLarge {
            width: 30_000,
            height: 30_000
        })
    ));
}
