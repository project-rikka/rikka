use rikka_test_property::Property;
use rikka_text_font::{FontFile, Tag};

use crate::support::{Request, shape_with};
use rikka_test_fonts::loaded_font;

const CASES: usize = 40;
const EDITS: std::ops::RangeInclusive<usize> = 1..=24;

fn table_ranges(data: &[u8], tags: &[&[u8; 4]]) -> Vec<std::ops::Range<usize>> {
    let file = FontFile::new(data).unwrap();
    let font = file.face(0).unwrap();
    tags.iter()
        .filter_map(|tag| font.table(Tag::new(tag)))
        .map(|table| {
            let start = table.as_ptr() as usize - data.as_ptr() as usize;
            start..start + table.len()
        })
        .collect()
}

fn corrupt_and_shape(original: &[u8], tables: &[&[u8; 4]], text: &str, request: &Request<'_>) {
    let ranges: Vec<_> = table_ranges(original, tables)
        .into_iter()
        .filter(|range| !range.is_empty())
        .collect();
    Property::new().cases(CASES).check(
        |source| {
            source.vec(EDITS, |source| {
                let range = source.pick(&ranges);
                (
                    range.start + source.below(range.len()),
                    source.int::<u8>(..),
                )
            })
        },
        |edits| {
            let mut data = original.to_vec();
            for (at, byte) in edits {
                data[at] = byte;
            }
            if FontFile::new(&data).and_then(|file| file.face(0)).is_ok() {
                shape_with(data.leak(), text, request);
            }
        },
    );
}

#[test]
fn corrupted_layout_never_panics_in_shapers() {
    for (file_name, text) in [
        ("NotoSans.ttf", "office affluent AVATAR é ñ 1/2"),
        ("NotoNaskhArabic.ttf", "بِسْمِ ٱللَّٰهِ ٱلرَّحْمَٰنِ لا"),
        ("NotoNastaliqUrdu.ttf", "پاکستان زندہ باد"),
        ("NotoSansDevanagari.ttf", "र्क्षि क्\u{200D}ष ि\u{94D} द्ध्र्य"),
        ("NotoSansBengali.ttf", "ন্ত্র ব্য্র কো র\u{200D}্য"),
        ("NotoSansKhmer.ttf", "ស្ត្រី ក្រ កើ ្ក"),
        ("NotoSansMyanmar.ttf", "သင်္ဘော ကြွ \u{103C}"),
        ("NotoSansJavanese.ttf", "ꦲꦏ꧀ꦱꦫ ꦏꦿꦺ ꦁꦏ"),
        ("NotoSerifTibetan.ttf", "བསྒྲུབས་ ཧཱུྃ \u{F71}"),
    ] {
        corrupt_and_shape(
            loaded_font(file_name),
            &[b"GSUB", b"GPOS", b"GDEF", b"cmap", b"hmtx"],
            text,
            &Request::default(),
        );
    }
}

#[test]
fn unusual_sequences_never_panic() {
    let data = loaded_font("NotoSans.ttf");
    let texts = [
        "\u{301}\u{302}\u{303}",
        "\u{200D}\u{200C}\u{200D}",
        "\u{FE0F}\u{FE0F}\u{E0100}",
        "\u{2044}\u{2044}1\u{2044}",
        "\u{34F}\u{301}\u{34F}",
        "a\u{E0020}\u{E007F}",
        "\u{1F3FB}\u{1F1E6}",
    ];
    for text in texts {
        for flags in [
            rikka_text_shape::BufferFlags::empty(),
            rikka_text_shape::BufferFlags::BEGINNING_OF_TEXT
                | rikka_text_shape::BufferFlags::END_OF_TEXT,
            rikka_text_shape::BufferFlags::PRODUCE_UNSAFE_TO_CONCAT
                | rikka_text_shape::BufferFlags::PRESERVE_DEFAULT_IGNORABLES,
        ] {
            shape_with(
                data,
                text,
                &Request {
                    flags,
                    ..Request::default()
                },
            );
        }
    }
}
