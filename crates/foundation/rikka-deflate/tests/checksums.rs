use rikka_deflate::{Adler32, Crc32, adler32, crc32};
use rikka_test_property::{Source, check};

const ADLER_MODULUS: u32 = 65_521;

fn reference_adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in data {
        a = (a + u32::from(byte)) % ADLER_MODULUS;
        b = (b + a) % ADLER_MODULUS;
    }
    b << 16 | a
}

#[test]
fn checksums_match_their_reference_values() {
    assert_eq!(crc32(b""), 0);
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    assert_eq!(adler32(b""), 1);
    assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
}

#[test]
fn checksums_agree_with_their_references_in_any_split() {
    check(
        |source| {
            let len = source.int(0..=70_000);
            let seed = source.int(..);
            let mut splits = source.vec(0..=6, |source| source.int(0..=len));
            splits.sort_unstable();
            (len, seed, splits)
        },
        |(len, seed, splits)| {
            let mut noise = Source::from_seed(seed);
            let data: Vec<u8> = (0..len).map(|_| noise.int(..)).collect();
            let mut reference = flate2::Crc::new();
            reference.update(&data);
            assert_eq!(crc32(&data), reference.sum());
            assert_eq!(adler32(&data), reference_adler32(&data));

            let (mut crc, mut adler) = (Crc32::new(), Adler32::new());
            let mut start = 0;
            for end in splits.into_iter().chain([len]) {
                crc.update(&data[start..end]);
                adler.update(&data[start..end]);
                start = end;
            }
            assert_eq!(crc.finish(), reference.sum());
            assert_eq!(adler.finish(), reference_adler32(&data));
        },
    );
}
