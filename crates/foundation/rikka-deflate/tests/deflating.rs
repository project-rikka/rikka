use std::io::{Read, Write};

use flate2::Compression;
use flate2::read::{DeflateDecoder, GzDecoder, ZlibDecoder};
use flate2::write::{DeflateEncoder, GzEncoder, ZlibEncoder};
use rikka_deflate::{Deflater, Inflater};
use rikka_test_property::Property;

use crate::support::{LEVELS, build, segments};

const ORACLE_LEVELS: std::ops::RangeInclusive<u32> = 0..=9;

fn read_all(mut reader: impl Read) -> Vec<u8> {
    let mut out = Vec::new();
    reader.read_to_end(&mut out).expect("oracle inflates");
    out
}

fn finish<W: Write>(
    mut encoder: W,
    data: &[u8],
    close: impl FnOnce(W) -> std::io::Result<Vec<u8>>,
) -> Vec<u8> {
    encoder.write_all(data).expect("oracle deflates");
    close(encoder).expect("oracle finishes")
}

#[test]
fn every_level_and_wrapper_round_trips_through_the_inflater_and_the_oracle() {
    Property::new().cases(32).check(
        |source| (segments(source, 24, 4096), source.bytes(0..=8)),
        |(segments, head)| {
            let data = build(&segments);
            let mut inflater = Inflater::new();
            for level in LEVELS {
                let mut deflater = Deflater::new(level);
                let label = format!("{level:?}");
                let mut raw = head.clone();
                deflater.deflate(&data, &mut raw);
                let mut zlib = head.clone();
                deflater.zlib(&data, &mut zlib);
                let mut gzip = head.clone();
                deflater.gzip(&data, &mut gzip);
                for stream in [&raw, &zlib, &gzip] {
                    assert_eq!(&stream[..head.len()], head.as_slice(), "{label}");
                }
                let (raw, zlib, gzip) =
                    (&raw[head.len()..], &zlib[head.len()..], &gzip[head.len()..]);

                assert_eq!(read_all(DeflateDecoder::new(raw)), data, "{label}");
                assert_eq!(read_all(ZlibDecoder::new(zlib)), data, "{label}");
                assert_eq!(read_all(GzDecoder::new(gzip)), data, "{label}");

                let mut out = head.clone();
                assert_eq!(
                    inflater.inflate(raw, &mut out, data.len()),
                    Ok(raw.len()),
                    "{label}"
                );
                assert_eq!(out, [head.as_slice(), &data].concat(), "{label}");
                let mut out = head.clone();
                assert_eq!(inflater.zlib(zlib, &mut out, data.len()), Ok(()), "{label}");
                assert_eq!(out[head.len()..], data, "{label}");
                let mut out = head.clone();
                assert_eq!(inflater.gzip(gzip, &mut out, data.len()), Ok(()), "{label}");
                assert_eq!(out[head.len()..], data, "{label}");
            }
        },
    );
}

#[test]
fn inflater_reads_what_the_oracle_writes_at_every_level() {
    Property::new().cases(32).check(
        |source| (segments(source, 24, 4096), source.int(ORACLE_LEVELS)),
        |(segments, level)| {
            let data = build(&segments);
            let compression = Compression::new(level);
            let mut inflater = Inflater::new();

            let raw = finish(
                DeflateEncoder::new(Vec::new(), compression),
                &data,
                DeflateEncoder::finish,
            );
            let mut out = Vec::new();
            assert_eq!(inflater.inflate(&raw, &mut out, data.len()), Ok(raw.len()));
            assert_eq!(out, data);

            let zlib = finish(
                ZlibEncoder::new(Vec::new(), compression),
                &data,
                ZlibEncoder::finish,
            );
            let mut out = Vec::new();
            assert_eq!(inflater.zlib(&zlib, &mut out, data.len()), Ok(()));
            assert_eq!(out, data);

            let gzip = finish(
                GzEncoder::new(Vec::new(), compression),
                &data,
                GzEncoder::finish,
            );
            let mut out = Vec::new();
            assert_eq!(inflater.gzip(&gzip, &mut out, data.len()), Ok(()));
            assert_eq!(out, data);
        },
    );
}
