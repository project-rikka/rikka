use rikka_deflate::{Deflater, Error, Inflater, Level};
use rikka_test_property::{Property, Source, check};

use crate::support::{LEVELS, Segment, build, segments};

const MOST_EXPANSION: usize = 1032;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wrapper {
    Raw,
    Zlib,
    Gzip,
}

const WRAPPERS: [Wrapper; 3] = [Wrapper::Raw, Wrapper::Zlib, Wrapper::Gzip];

fn compress(wrapper: Wrapper, level: Level, data: &[u8]) -> Vec<u8> {
    let mut deflater = Deflater::new(level);
    let mut stream = Vec::new();
    match wrapper {
        Wrapper::Raw => deflater.deflate(data, &mut stream),
        Wrapper::Zlib => deflater.zlib(data, &mut stream),
        Wrapper::Gzip => deflater.gzip(data, &mut stream),
    }
    stream
}

fn decompress(
    wrapper: Wrapper,
    stream: &[u8],
    out: &mut Vec<u8>,
    limit: usize,
) -> Result<(), Error> {
    let mut inflater = Inflater::new();
    match wrapper {
        Wrapper::Raw => inflater.inflate(stream, out, limit).map(|consumed| {
            assert!(
                consumed <= stream.len(),
                "consumed {consumed} of {} bytes",
                stream.len()
            );
        }),
        Wrapper::Zlib => inflater.zlib(stream, out, limit),
        Wrapper::Gzip => inflater.gzip(stream, out, limit),
    }
}

#[derive(Debug)]
struct Case {
    wrapper: Wrapper,
    level: Level,
    segments: Vec<Segment>,
}

impl Case {
    fn generate(source: &mut Source, wrappers: &[Wrapper], longest: usize) -> Case {
        Case {
            wrapper: source.pick(wrappers),
            level: source.pick(&LEVELS),
            segments: segments(source, 8, longest),
        }
    }

    fn data(&self) -> Vec<u8> {
        build(&self.segments)
    }

    fn stream(&self) -> Vec<u8> {
        compress(self.wrapper, self.level, &self.data())
    }
}

fn assert_bounded(stream: &[u8], head: &[u8], out: &[u8], limit: usize) {
    assert_eq!(&out[..head.len()], head, "bytes before the output are kept");
    let produced = out.len() - head.len();
    assert!(
        produced <= limit,
        "{produced} bytes exceed the limit {limit}"
    );
    assert!(
        produced <= MOST_EXPANSION * stream.len(),
        "{produced} bytes from a {}-byte stream",
        stream.len()
    );
}

#[test]
fn arbitrary_bytes_never_panic_or_exceed_their_bounds() {
    check(
        |source| {
            (
                source.pick(&WRAPPERS),
                source.bytes(0..=512),
                source.bytes(0..=4),
                source.int(0..=1 << 16),
            )
        },
        |(wrapper, stream, head, limit)| {
            let mut out = head.clone();
            let _ = decompress(wrapper, &stream, &mut out, limit);
            assert_bounded(&stream, &head, &out, limit);
        },
    );
}

#[test]
fn mutated_streams_never_panic_or_exceed_their_bounds() {
    check(
        |source| {
            let case = Case::generate(source, &WRAPPERS, 1024);
            let mutated = source.mutate(&case.stream());
            let limit = source.int(0..=case.data().len() * 2 + 64);
            (case.wrapper, mutated, limit)
        },
        |(wrapper, stream, limit)| {
            let mut out = vec![0xEE];
            let _ = decompress(wrapper, &stream, &mut out, limit);
            assert_bounded(&stream, &[0xEE], &out, limit);
        },
    );
}

#[test]
fn streams_cut_before_their_end_are_truncated_without_invented_bytes() {
    check(
        |source| {
            let case = Case::generate(source, &WRAPPERS, 2048);
            let cut = source.below(case.stream().len());
            (case, cut)
        },
        |(case, cut)| {
            let (data, stream) = (case.data(), case.stream());
            let mut out = Vec::new();
            let result = decompress(case.wrapper, &stream[..cut], &mut out, data.len() + 1);
            assert_eq!(result, Err(Error::Truncated));
            assert!(
                data.starts_with(&out),
                "{} bytes out are not a prefix of the data",
                out.len()
            );
        },
    );
}

#[test]
fn limits_below_the_size_report_too_large() {
    check(
        |source| {
            let case = Case::generate(source, &WRAPPERS, 4096);
            let limit = source.int(0..=case.data().len());
            (case, limit)
        },
        |(case, limit)| {
            let (data, stream) = (case.data(), case.stream());
            let mut out = Vec::new();
            let result = decompress(case.wrapper, &stream, &mut out, limit);
            if limit < data.len() {
                assert_eq!(result, Err(Error::TooLarge { limit }));
            } else {
                assert_eq!(result, Ok(()));
            }
            assert!(data.starts_with(&out));
        },
    );
}

#[test]
fn damaged_trailers_fail_their_checksum() {
    Property::new().cases(64).check(
        |source| {
            let case = Case::generate(source, &[Wrapper::Zlib, Wrapper::Gzip], 512);
            let trailer = if case.wrapper == Wrapper::Zlib { 4 } else { 8 };
            (source.below(trailer), source.below(8), case)
        },
        |(byte, bit, case)| {
            let mut stream = case.stream();
            let at = stream.len() - 1 - byte;
            stream[at] ^= 1 << bit;
            let mut out = Vec::new();
            assert_eq!(
                decompress(case.wrapper, &stream, &mut out, case.data().len()),
                Err(Error::Checksum)
            );
        },
    );
}

#[test]
fn malformed_headers_are_refused() {
    let cases: [(Wrapper, &[u8], Error); 5] = [
        (Wrapper::Zlib, &[0x78, 0xBB, 0, 0], Error::UnsupportedHeader),
        (Wrapper::Zlib, &[0x78, 0x20, 0, 0], Error::UnsupportedHeader),
        (
            Wrapper::Gzip,
            &[
                0x1F, 0x8B, 0x08, 0xE0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            Error::UnsupportedHeader,
        ),
        (Wrapper::Raw, &[0x07], Error::Malformed),
        (
            Wrapper::Raw,
            &[
                0x05, 0xC0, 0x81, 0x08, 0x00, 0x00, 0x00, 0x00, 0x20, 0xB6, 0xFD, 0xA5, 0x1E,
            ],
            Error::Truncated,
        ),
    ];
    for (wrapper, stream, expected) in cases {
        let mut out = Vec::new();
        assert_eq!(
            decompress(wrapper, stream, &mut out, 1 << 20),
            Err(expected),
            "{stream:02x?}"
        );
        assert!(out.len() <= MOST_EXPANSION * stream.len(), "{stream:02x?}");
    }
}
