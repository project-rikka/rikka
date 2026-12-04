use std::io::Cursor;
use std::sync::OnceLock;

use rikka_png::{Layout, Text, probe};
use rikka_test_property::{Property, Source, check};

use crate::support::{SIGNATURE, allocated_by, chunk, header, texture, zlib};

const PROBE_ALLOWANCE: usize = 96 << 20;
const PROBE_ALLOWANCE_PER_BYTE: usize = 8;
const BOMB_RUN: usize = (4 << 20) + 1;
const KEYWORD_LETTERS: [char; 6] = ['A', 'b', 'Q', 'z', ':', '\u{e9}'];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Form {
    Plain,
    Compressed,
    International,
}

fn without_nul(text: String, highest: char) -> String {
    text.chars()
        .map(|character| match character {
            '\0' => '?',
            character if character > highest => '?',
            character => character,
        })
        .collect()
}

#[test]
fn probe_reads_every_text_form_the_oracle_writes() {
    check(
        |source| {
            source.vec(0..=4, |source| {
                let form = source.pick(&[Form::Plain, Form::Compressed, Form::International]);
                let keyword: String = std::iter::once('k')
                    .chain(source.vec(0..=11, |source| source.pick(&KEYWORD_LETTERS)))
                    .collect();
                let highest = match form {
                    Form::International => char::MAX,
                    _ => '\u{ff}',
                };
                (form, keyword, without_nul(source.string(0..=40), highest))
            })
        },
        |entries| {
            let mut bytes = Vec::new();
            {
                let mut encoder = png::Encoder::new(&mut bytes, 5, 4);
                encoder.set_color(png::ColorType::Rgb);
                encoder.set_depth(png::BitDepth::Sixteen);
                for (form, keyword, text) in &entries {
                    let (keyword, text) = (keyword.clone(), text.clone());
                    match form {
                        Form::Plain => encoder.add_text_chunk(keyword, text),
                        Form::Compressed => encoder.add_ztxt_chunk(keyword, text),
                        Form::International => encoder.add_itxt_chunk(keyword, text),
                    }
                    .expect("adds text");
                }
                let mut writer = encoder.write_header().expect("writes header");
                writer
                    .write_image_data(&texture(5 * 4 * 6, 4))
                    .expect("writes pixels");
                writer.finish().expect("finishes");
            }

            let info = probe(Cursor::new(&bytes)).expect("probes");
            assert_eq!((info.width, info.height), (5, 4));
            assert_eq!(info.layout, Layout::Rgb16);
            let mut read: Vec<(String, String)> = info
                .text
                .into_iter()
                .map(|Text { keyword, text }| (keyword, text))
                .collect();
            let mut written: Vec<(String, String)> = entries
                .into_iter()
                .map(|(_, keyword, text)| (keyword, text))
                .collect();
            read.sort();
            written.sort();
            assert_eq!(read, written);

            let header_only = probe(Cursor::new(&bytes[..8 + 12 + 13])).expect("header is enough");
            assert_eq!((header_only.width, header_only.height), (5, 4));
        },
    );
}

fn bomb() -> &'static [u8] {
    static BOMB: OnceLock<Vec<u8>> = OnceLock::new();
    BOMB.get_or_init(|| zlib(&vec![b'a'; BOMB_RUN]))
}

const TRUNCATED_LITERALS: [u8; 15] = [
    0x78, 0x01, 0x05, 0xC0, 0x81, 0x08, 0x00, 0x00, 0x00, 0x00, 0x20, 0xB6, 0xFD, 0xA5, 0x1E,
];

#[derive(Clone, Debug)]
enum Piece {
    CompressedBomb,
    InternationalBomb,
    MutatedBomb(Vec<u8>),
    TruncatedLiterals,
    Plain(Vec<u8>),
    Data(Vec<u8>),
    Exif(Vec<u8>),
    Unknown(Vec<u8>),
    Damaged(Vec<u8>),
}

fn piece(source: &mut Source) -> Piece {
    match source.below(9) {
        0 => Piece::CompressedBomb,
        1 => Piece::InternationalBomb,
        2 => Piece::MutatedBomb(source.mutate(bomb())),
        3 => Piece::TruncatedLiterals,
        4 => Piece::Plain(source.bytes(0..=64)),
        5 => Piece::Data(source.bytes(0..=64)),
        6 => Piece::Exif(source.bytes(0..=64)),
        7 => Piece::Unknown(source.bytes(0..=64)),
        _ => Piece::Damaged(source.bytes(0..=64)),
    }
}

fn soup(pieces: &[Piece], cut: Option<usize>) -> Vec<u8> {
    let mut png = SIGNATURE.to_vec();
    chunk(&mut png, b"IHDR", &header(3, 2, 8, 6, 0));
    for piece in pieces {
        match piece {
            Piece::CompressedBomb => chunk(&mut png, b"zTXt", &[b"Bomb\0\0", bomb()].concat()),
            Piece::InternationalBomb => {
                chunk(&mut png, b"iTXt", &[b"Bomb\0\x01\0\0\0", bomb()].concat());
            }
            Piece::MutatedBomb(stream) => {
                chunk(&mut png, b"zTXt", &[b"Bomb\0\0", &stream[..]].concat())
            }
            Piece::TruncatedLiterals => {
                chunk(
                    &mut png,
                    b"zTXt",
                    &[&b"Cut\0\0"[..], &TRUNCATED_LITERALS].concat(),
                );
            }
            Piece::Plain(text) => chunk(&mut png, b"tEXt", &[b"Note\0", &text[..]].concat()),
            Piece::Data(bytes) => chunk(&mut png, b"IDAT", bytes),
            Piece::Exif(bytes) => chunk(&mut png, b"eXIf", bytes),
            Piece::Unknown(bytes) => chunk(&mut png, b"ruSt", bytes),
            Piece::Damaged(bytes) => {
                chunk(&mut png, b"zTXt", bytes);
                let last = png.len() - 1;
                png[last] ^= 0x5A;
            }
        }
    }
    chunk(&mut png, b"IEND", &[]);
    if let Some(cut) = cut {
        png.truncate(cut.min(png.len()));
    }
    png
}

#[test]
fn probe_work_stays_within_its_budget_on_chunk_soups() {
    Property::new().cases(32).check(
        |source| {
            let pieces = source.vec(0..=48, piece);
            let cut = source.chance(0.2).then(|| source.int(0..=1 << 16));
            (pieces, cut)
        },
        |(pieces, cut)| {
            let png = soup(&pieces, cut);
            let (info, allocated) = allocated_by(|| probe(Cursor::new(&png)));
            let allowance = PROBE_ALLOWANCE + PROBE_ALLOWANCE_PER_BYTE * png.len();
            assert!(
                allocated <= allowance,
                "probe allocated {allocated} bytes for a {}-byte file",
                png.len()
            );
            if let Ok(info) = info {
                assert_eq!((info.width, info.height), (3, 2));
            }
        },
    );
}
