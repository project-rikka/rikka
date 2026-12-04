use rikka_png::{Decoder, Error, Limits, Samples};
use rikka_test_property::{Source, check};

use crate::support::{assemble, chunks, header, rgba_png, texture, zlib};

const SMALL_LIMITS: Limits = Limits {
    max_width: 64,
    max_height: 64,
    max_bytes: 64 * 64 * 8,
};

fn sample() -> Vec<u8> {
    rgba_png(12, 9, &texture(12 * 9 * 4, 3))
}

fn generated(source: &mut Source) -> Vec<u8> {
    let (width, height) = (source.int(1..=24u32), source.int(1..=16u32));
    rgba_png(
        width,
        height,
        &texture(width as usize * height as usize * 4, source.int(..)),
    )
}

fn decode(png: &[u8]) -> Result<rikka_png::Decoded, Error> {
    Decoder::new().decode(png, &Limits::UNLIMITED)
}

#[test]
fn every_truncation_fails_without_panicking() {
    check(
        |source| {
            let png = generated(source);
            let cut = source.below(png.len() - 12);
            (png, cut)
        },
        |(png, cut)| {
            let error = decode(&png[..cut]).expect_err("truncated");
            assert!(
                matches!(
                    error,
                    Error::Signature | Error::Truncated | Error::NoImageData | Error::Data(_)
                ),
                "cut at {cut}: {error:?}"
            );
            assert!(
                decode(&png[..png.len() - 12]).is_ok(),
                "only IEND is missing"
            );
        },
    );
}

#[test]
fn mutated_files_never_panic_and_decode_consistently() {
    check(
        |source| {
            let png = generated(source);
            source.mutate(&png)
        },
        |png| {
            let mut decoder = Decoder::new();
            if let Ok(decoded) = decoder.decode(&png, &SMALL_LIMITS) {
                let picture = decoded.picture;
                let samples = match &picture.samples {
                    Samples::U8(samples) => samples.len(),
                    Samples::U16(samples) => samples.len() * 2,
                };
                let pixels = picture.width as usize * picture.height as usize;
                assert_eq!(samples, pixels * picture.layout.bytes_per_pixel());
            }
            let mut rgba = Vec::new();
            if let Ok((width, height)) = decoder.rgba8(&png, &SMALL_LIMITS, &mut rgba) {
                assert_eq!(rgba.len(), width as usize * height as usize * 4);
            }
            let _ = decoder.animation(&png, &SMALL_LIMITS);
            let _ = rikka_png::probe(std::io::Cursor::new(&png));
        },
    );
}

#[test]
fn checksums_guard_critical_chunks_and_skip_ancillary_ones() {
    let mut png = sample();
    let last_data_byte = png.len() - 12 - 4 - 1;
    png[last_data_byte] ^= 0x10;
    assert!(matches!(decode(&png), Err(Error::Checksum(kind)) if &kind.0 == b"IDAT"));

    let parts = chunks(&sample());
    let mut with_text = assemble(&[
        (b"IHDR", parts[0].1.clone()),
        (b"tEXt", b"Title\0picture".to_vec()),
        (b"IDAT", parts[1].1.clone()),
        (b"IEND", Vec::new()),
    ]);
    let text_at = 8 + 12 + 13 + 8;
    with_text[text_at] ^= 0x01;
    assert_eq!(
        decode(&with_text).expect("ancillary damage is skipped"),
        decode(&sample()).expect("decodes")
    );
}

#[test]
fn limits_refuse_oversized_headers_before_allocating() {
    let huge = assemble(&[
        (b"IHDR", header(0x7FFF_FFFF, 0x7FFF_FFFF, 16, 6, 0)),
        (b"IDAT", zlib(&[0; 64])),
        (b"IEND", Vec::new()),
    ]);
    assert!(matches!(
        decode(&huge),
        Err(Error::LimitsExceeded {
            width: 0x7FFF_FFFF,
            height: 0x7FFF_FFFF
        })
    ));

    let png = sample();
    let mut decoder = Decoder::new();
    let limits = |max_width, max_height, max_bytes| Limits {
        max_width,
        max_height,
        max_bytes,
    };
    for refused in [
        limits(11, 100, u64::MAX),
        limits(100, 8, u64::MAX),
        limits(100, 100, 12 * 9 * 4 - 1),
    ] {
        assert!(matches!(
            decoder.decode(&png, &refused),
            Err(Error::LimitsExceeded { .. })
        ));
        let mut rgba = Vec::new();
        assert!(matches!(
            decoder.rgba8(&png, &refused, &mut rgba),
            Err(Error::LimitsExceeded { .. })
        ));
    }
    assert!(decoder.decode(&png, &limits(12, 9, 12 * 9 * 4)).is_ok());
}
