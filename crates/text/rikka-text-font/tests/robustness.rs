use std::cell::RefCell;
use std::fmt;
use std::ops::Range;

use rikka_test_property::{Property, Source};
use rikka_text_font::{
    Font, FontFile, GlyphId, Location, NameId, OutlineScratch, OutlineSink, Tag,
};

const PROBES: std::ops::RangeInclusive<usize> = 1..=24;
const EDITS: std::ops::RangeInclusive<usize> = 1..=16;

struct Discard;

impl OutlineSink for Discard {
    fn move_to(&mut self, _: f32, _: f32) {}
    fn line_to(&mut self, _: f32, _: f32) {}
    fn quad_to(&mut self, _: f32, _: f32, _: f32, _: f32) {}
    fn cubic_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {}
    fn close(&mut self) {}
}

#[derive(Debug)]
struct Probes {
    glyphs: Vec<u16>,
    codepoints: Vec<u32>,
}

fn probes(source: &mut Source) -> Probes {
    Probes {
        glyphs: source.vec(PROBES, |source| source.int(..)),
        codepoints: source.vec(PROBES, |source| source.int(..0x11_0000)),
    }
}

fn exercise(font: &Font<'_>, probes: &Probes, scratch: &mut OutlineScratch) {
    let location = font.location([
        (Tag::new(b"wght"), 700.0),
        (Tag::new(b"opsz"), 20.0),
        (Tag::new(b"FILL"), 1.0),
    ]);
    let _ = font.named_instance_location(0);
    let _ = font.metrics(&location);
    let metrics = font.glyph_metrics(&location);
    let glyph_count = u32::from(font.glyph_count()) + 2;
    for &raw in &probes.glyphs {
        let glyph = GlyphId((u32::from(raw) % glyph_count) as u16);
        let _ = metrics.advance_width(glyph);
        let _ = metrics.left_side_bearing(glyph);
        let _ = metrics.advance_height(glyph);
        for at in [&Location::default(), &location] {
            let _ = font.outline(glyph, at, scratch, &mut Discard);
            let _ = font.glyph_bounds(glyph, at, scratch);
        }
        let _ = font.post().and_then(|post| post.glyph_name(glyph));
    }
    if let Some(charmap) = font.charmap() {
        for &codepoint in &probes.codepoints {
            let _ = charmap.map(codepoint);
            let _ = charmap.map_variant(codepoint, 0xFE0F);
        }
        let mut mappings = 0;
        charmap.for_each_mapping(|_, _| mappings += 1);
    }
    if let Some(name) = font.name() {
        let _ = name.get(NameId::FAMILY);
        let _ = name.localized(NameId::FULL_NAME, "ja");
    }
    if let Some(stat) = font.stat() {
        let _ = stat.design_axes().count();
        let _ = stat.axis_values().count();
    }
    if let Some(fvar) = font.fvar() {
        let _ = fvar
            .instances()
            .map(|instance| instance.coordinates().count())
            .sum::<usize>();
    }
}

fn read_u32(data: &[u8], at: usize) -> usize {
    u32::from_be_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]) as usize
}

fn face_offset(data: &[u8]) -> usize {
    match &data[..4] {
        b"ttcf" => read_u32(data, 12),
        _ => 0,
    }
}

fn table_range(data: &[u8], tag: &[u8; 4]) -> Option<Range<usize>> {
    let face = face_offset(data);
    let count = u16::from_be_bytes([data[face + 4], data[face + 5]]) as usize;
    (0..count).find_map(|index| {
        let record = face + 12 + index * 16;
        (&data[record..record + 4] == tag).then(|| {
            let start = read_u32(data, record + 8);
            start..start + read_u32(data, record + 12)
        })
    })
}

struct Edited<'a> {
    bytes: std::cell::RefMut<'a, Vec<u8>>,
    original: &'a [u8],
    edits: &'a [(usize, u8)],
}

impl<'a> Edited<'a> {
    fn new(data: &'a RefCell<Vec<u8>>, original: &'a [u8], edits: &'a [(usize, u8)]) -> Self {
        let mut bytes = data.borrow_mut();
        for &(at, byte) in edits {
            bytes[at] = byte;
        }
        Edited {
            bytes,
            original,
            edits,
        }
    }
}

impl Drop for Edited<'_> {
    fn drop(&mut self) {
        for &(at, _) in self.edits {
            self.bytes[at] = self.original[at];
        }
    }
}

#[derive(Debug)]
struct Corruption {
    edits: Vec<(usize, u8)>,
    probes: Probes,
}

fn corrupt_tables(file: &str, tables: &[&[u8; 4]], cases: usize) {
    let original = rikka_test_fonts::font_bytes(file);
    let ranges: Vec<Range<usize>> = tables
        .iter()
        .filter_map(|tag| table_range(&original, tag))
        .filter(|range| !range.is_empty() && range.end <= original.len())
        .collect();
    assert!(!ranges.is_empty(), "{file} has none of the tables");
    let data = RefCell::new(original.clone());
    let scratch = RefCell::new(OutlineScratch::new());
    Property::new().cases(cases).check(
        |source| {
            let range = source.pick(&ranges);
            Corruption {
                edits: source.vec(EDITS, |source| {
                    (range.start + source.below(range.len()), source.int(..))
                }),
                probes: probes(source),
            }
        },
        |corruption| {
            let damaged = Edited::new(&data, &original, &corruption.edits);
            if let Ok(file) = FontFile::new(&damaged.bytes)
                && let Ok(font) = file.face(0)
            {
                exercise(&font, &corruption.probes, &mut scratch.borrow_mut());
            }
        },
    );
}

#[test]
fn corrupted_truetype_tables_never_panic() {
    corrupt_tables(
        "InterVariable.ttf",
        &[
            b"glyf", b"loca", b"gvar", b"hmtx", b"hhea", b"HVAR", b"MVAR", b"cmap", b"name",
            b"post", b"fvar", b"avar", b"STAT", b"OS/2", b"head", b"maxp",
        ],
        256,
    );
    corrupt_tables(
        "MaterialSymbolsSharp[FILL,GRAD,opsz,wght].ttf",
        &[b"glyf", b"loca", b"gvar", b"HVAR", b"fvar", b"avar"],
        96,
    );
}

#[test]
fn corrupted_auxiliary_tables_never_panic() {
    corrupt_tables(
        "NotoSansDevanagari.ttf",
        &[b"glyf", b"loca", b"gvar", b"cmap", b"avar", b"fvar"],
        96,
    );
    corrupt_tables(
        "Font Awesome 7 Free-Solid-900.otf",
        &[b"CFF ", b"cmap", b"hmtx", b"name", b"post"],
        96,
    );
}

#[test]
fn corrupted_cff2_tables_never_panic() {
    corrupt_tables(
        "NotoSansCJK-VF.otf.ttc",
        &[b"CFF2", b"HVAR", b"fvar", b"cmap", b"name"],
        96,
    );
}

struct Damaged(Vec<u8>);

impl fmt::Debug for Damaged {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} damaged bytes", self.0.len())
    }
}

#[test]
fn mutated_and_truncated_files_never_panic() {
    let original = rikka_test_fonts::font_bytes("JetBrainsMono-Regular.ttf");
    let scratch = RefCell::new(OutlineScratch::new());
    Property::new().cases(96).check(
        |source| {
            let damaged = match source.bool() {
                true => source.mutate(&original),
                false => original[..source.below(original.len() + 1)].to_vec(),
            };
            (Damaged(damaged), probes(source))
        },
        |(damaged, probes)| {
            if let Ok(file) = FontFile::new(&damaged.0)
                && let Ok(font) = file.face(0)
            {
                exercise(&font, &probes, &mut scratch.borrow_mut());
            }
        },
    );
}
