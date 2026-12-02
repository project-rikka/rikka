use rikka_image::{Error, Image, read};

fn chunk(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut checked = kind.to_vec();
    checked.extend_from_slice(body);
    let mut out = (body.len() as u32).to_be_bytes().to_vec();
    out.extend_from_slice(&checked);
    out.extend_from_slice(&rikka_deflate::crc32(&checked).to_be_bytes());
    out
}

fn png(width: u32, height: u32, raw: &[u8]) -> Vec<u8> {
    let mut header = width.to_be_bytes().to_vec();
    header.extend_from_slice(&height.to_be_bytes());
    header.extend_from_slice(&[8, 6, 0, 0, 0]);
    let mut data = Vec::new();
    rikka_deflate::Deflater::new(rikka_deflate::Level::Best).zlib(raw, &mut data);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    out.extend(chunk(b"IHDR", &header));
    out.extend(chunk(b"IDAT", &data));
    out.extend(chunk(b"IEND", &[]));
    out
}

#[test]
fn png_checksums_bombs_and_giant_headers_are_refused() {
    let honest = png(2, 2, &[0; 18]);
    assert!(Image::from_bytes(&honest).is_ok());

    let mut wrong_sum = honest.clone();
    let data_at = 8 + 25 + 8;
    wrong_sum[data_at + 3] ^= 0x20;
    assert!(matches!(
        Image::from_bytes(&wrong_sum),
        Err(Error::Decoding(_))
    ));

    let bomb = png(2, 2, &vec![0; 32 << 20]);
    assert!(bomb.len() < 64 << 10);
    assert!(matches!(Image::from_bytes(&bomb), Err(Error::Decoding(_))));

    let giant = png(40_000, 40_000, &[0; 64]);
    assert!(matches!(
        Image::from_bytes(&giant),
        Err(Error::LimitsExceeded(_))
    ));
    assert!(matches!(
        read(&giant).no_alloc_limit().decode(),
        Err(Error::Decoding(_))
    ));
}
