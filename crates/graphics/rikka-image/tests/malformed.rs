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

fn radiance(width: usize, pixels: &[[u8; 4]]) -> Vec<u8> {
    let mut out = format!("#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 1 +X {width}\n").into_bytes();
    out.extend(pixels.iter().flatten());
    out
}

#[test]
fn radiance_runs_fill_their_count_and_empty_runs_are_refused() {
    const PIXEL: [u8; 4] = [64, 32, 16, 129];
    const RUN: [u8; 3] = [1, 1, 1];
    let run = |count: u8| [RUN[0], RUN[1], RUN[2], count];
    let empty_runs = [[PIXEL].as_slice(), &[run(0); 1024]].concat();
    let cases: [(&str, usize, Vec<[u8; 4]>, bool); 5] = [
        ("short run", 4, vec![PIXEL, run(3)], true),
        (
            "run continued in higher digits",
            300,
            vec![PIXEL, run(1), run(2)],
            true,
        ),
        (
            "runs past the scanline end",
            40,
            vec![PIXEL, run(255), run(255), run(255), run(255)],
            true,
        ),
        ("empty run", 4, vec![PIXEL, run(0), run(3)], false),
        ("many empty runs", 4, empty_runs, false),
    ];
    for (name, width, pixels, decodes) in cases {
        let decoded = read(radiance(width, &pixels)).decode();
        if !decodes {
            assert!(
                matches!(decoded, Err(Error::Decoding(_))),
                "{name}: {decoded:?}"
            );
            continue;
        }
        let image = decoded.unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(image.width() as usize, width, "{name}");
        let samples = image.rgba32f();
        let (texels, _) = samples.as_chunks::<4>();
        assert!(texels.iter().all(|texel| *texel == texels[0]), "{name}");
        assert_eq!(texels[0], [0.5, 0.25, 0.125, 1.0], "{name}");
    }
}
