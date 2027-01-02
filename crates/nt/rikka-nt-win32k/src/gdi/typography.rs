use std::sync::Arc;

use rikka_nt_abi::{NtStatus, Plain};
use rikka_nt_kernel::subsystem::{
    User, code_page, copy_in, copy_out, system_language, windows_path, written_at,
};

use rikka_text_font::ScriptPlacement;
use smallvec::SmallVec;

use super::font::{Font, LoadedFace, fonts};
use super::gdi;
use super::objects::bytes_of;
use super::writing::Spacing;
use crate::geometry::Point;
use crate::text::{has_wide_letters, to_ansi};

fn font_of(dc: u32) -> Option<Arc<Font>> {
    gdi()?.selected_font(dc)
}

#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub(super) struct TextMetrics {
    pub(super) height: i32,
    ascent: i32,
    descent: i32,
    internal_leading: i32,
    external_leading: i32,
    pub(super) average_width: i32,
    maximum_width: i32,
    weight: i32,
    overhang: i32,
    aspect: [i32; 2],
    first: u16,
    last: u16,
    default: u16,
    space: u16,
    is_italic: u8,
    is_underlined: u8,
    is_struck_out: u8,
    pub(super) pitch_and_family: u8,
    charset: u8,
    padding: [u8; 3],
}

unsafe impl Plain for TextMetrics {}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub(crate) struct AnsiMetrics {
    outline_len: u32,
    first: u8,
    last: u8,
    default: u8,
    space: u8,
}

unsafe impl Plain for AnsiMetrics {}

const OUTLINE_LEN: usize = 0xe8;

impl AnsiMetrics {
    fn new(metrics: &TextMetrics, names: &[&str]) -> Self {
        const SIGNS_AT: u16 = 0xf000;
        let narrow = |letter: u16| {
            u8::try_from(letter ^ SIGNS_AT)
                .or_else(|_| u8::try_from(letter))
                .unwrap_or(u8::MAX)
        };
        let names: usize = names.iter().map(|name| to_ansi(name).len() + 1).sum();
        Self {
            outline_len: (OUTLINE_LEN + names) as u32,
            first: narrow(metrics.first),
            last: narrow(metrics.last),
            default: narrow(metrics.default),
            space: narrow(metrics.space),
        }
    }
}

pub(crate) fn describe_font(font: &Font) -> ([i32; 2], impl Plain) {
    let metrics = metrics_of(font);
    ([metrics.average_width, metrics.height], metrics)
}

#[derive(Clone, Copy, Debug)]
struct Ruler {
    along: f32,
    down: f32,
}

impl Ruler {
    fn new(font: &Font) -> Self {
        let (along, down) = font.units();
        Self { along, down }
    }

    fn x(&self, pixels: i32) -> i32 {
        if self.along == 1.0 {
            return pixels;
        }
        (pixels as f32 / self.along).round() as i32
    }

    fn y(&self, pixels: i32) -> i32 {
        (pixels as f32 / self.down).round() as i32
    }
}

const WESTERN: (u16, u8) = (1252, 0);
const CHARSETS: [(u16, u8); 15] = [
    WESTERN,
    (874, 222),
    (932, 128),
    (936, 134),
    (949, 129),
    (950, 136),
    (1250, 238),
    (1251, 204),
    (1253, 161),
    (1254, 162),
    (1255, 177),
    (1256, 178),
    (1257, 186),
    (1258, 163),
    (1361, 130),
];

pub(crate) fn system_charset() -> u8 {
    let system = code_page().number();
    let known = CHARSETS.iter().find(|(page, _)| *page == system);
    known.unwrap_or(&WESTERN).1
}

fn page_of(charset: u8) -> u16 {
    let system = code_page().number();
    if charset == WESTERN.1 && has_wide_letters() {
        return system;
    }
    let known = CHARSETS.iter().find(|(_, known)| *known == charset);
    known.map_or(system, |(page, _)| *page)
}

fn charset_of(font: &Font, wanted: u8) -> u8 {
    const DEFAULT_CHARSET: u8 = 1;
    let of_system = system_charset();
    let face = font.first_face();
    let has_signs = face.is_some_and(|face| face.signs().is_some());
    if wanted != DEFAULT_CHARSET && !has_signs {
        return wanted;
    }
    let known = face.map(LoadedFace::charsets).unwrap_or_default();
    if known.contains(&of_system) {
        of_system
    } else {
        known.first().copied().unwrap_or(of_system)
    }
}

pub(super) fn metrics_of(font: &Font) -> TextMetrics {
    let ruler = Ruler::new(font);
    const VARIABLE_VECTOR_TRUETYPE: u8 = 0x07;
    const VECTOR_TRUETYPE: u8 = 0x06;
    const LETTERS: [u16; 2] = [0x20, 0xffff];
    let (ascent, descent) = (ruler.y(font.line.ascent), ruler.y(font.line.descent));
    let signs = font.first_face().and_then(LoadedFace::signs);
    let [first, last] = signs.unwrap_or(LETTERS);
    TextMetrics {
        height: ascent + descent,
        ascent,
        descent,
        internal_leading: ruler.y(font.line.internal_leading),
        external_leading: ruler.y(font.line.external_leading),
        average_width: ruler.x(font.line.average_width),
        maximum_width: ruler.x(font.line.maximum_width),
        weight: if font.wanted.weight == 0 {
            400
        } else {
            font.wanted.weight
        },
        overhang: 0,
        aspect: [96; 2],
        first,
        last,
        default: 0x1f,
        space: 0x20,
        is_italic: font.wanted.is_italic,
        is_underlined: font.wanted.is_underlined,
        is_struck_out: font.wanted.is_struck_out,
        pitch_and_family: if font.is_fixed_pitch() {
            VECTOR_TRUETYPE
        } else {
            VARIABLE_VECTOR_TRUETYPE
        },
        charset: charset_of(font, font.wanted.charset),
        padding: [0; 3],
    }
}

pub(crate) fn text_metrics(dc: u32, to: User<u8>, len: u32) -> bool {
    let Some(font) = font_of(dc) else {
        return false;
    };
    let metrics = metrics_of(&font);
    let mut bytes = bytes_of(metrics);
    bytes.extend(bytes_of(AnsiMetrics::new(&metrics, &[])));
    let len = bytes.len().min(len as usize);
    copy_out(to.address(), &bytes[..len]).is_ok()
}

pub(crate) fn outline_metrics(dc: u32, len: u32, to: User<u8>, ansi: User<AnsiMetrics>) -> u32 {
    let Some(font) = font_of(dc) else {
        return 0;
    };
    let family = font.family();
    let [full_name, style] = font
        .first_face()
        .map_or_else(Default::default, |face| face.names.clone());
    let names = [&*family, &*family, &*style, &*full_name];
    let metrics = metrics_of(&font);
    if let Some(ansi) = ansi.given()
        && ansi.write(AnsiMetrics::new(&metrics, &names)).is_err()
    {
        return 0;
    }
    let names: Vec<Vec<u8>> = names
        .iter()
        .map(|name| {
            name.encode_utf16()
                .chain([0])
                .flat_map(u16::to_le_bytes)
                .collect()
        })
        .collect();
    let total = OUTLINE_LEN + names.iter().map(Vec::len).sum::<usize>();
    if to.is_null() {
        return total as u32;
    }
    let mut bytes = Vec::with_capacity(total);
    bytes.extend((total as u32).to_le_bytes());
    bytes.extend(bytes_of(metrics));
    bytes.resize(OUTLINE_LEN, 0);
    describe_design(&font, &mut bytes);
    let mut at = OUTLINE_LEN as u64;
    for (index, name) in names.iter().enumerate() {
        let field = 0xc8 + index * 8;
        bytes[field..field + 8].copy_from_slice(&at.to_le_bytes());
        at += name.len() as u64;
    }
    for name in &names {
        bytes.extend(name);
    }
    let len = bytes.len().min(len as usize);
    match copy_out(to.address(), &bytes[..len]) {
        Ok(()) => len as u32,
        Err(_) => 0,
    }
}

fn describe_design(font: &Font, bytes: &mut [u8]) {
    const PANOSE: usize = 0x41;
    const EM: usize = 0x60;
    const TENTHS: f32 = 10.0;
    const SMALLEST: i32 = 9;
    let Some(design) = font.design() else {
        return;
    };
    let ruler = Ruler::new(font);
    let across = |units: f32| ruler.x((units * design.scale.0).round() as i32);
    let down = |units: f32| ruler.y((units * design.scale.1).round() as i32);
    bytes[PANOSE..PANOSE + design.panose.len()].copy_from_slice(&design.panose);
    let metrics = &design.metrics;
    let slope = metrics.italic_angle.to_radians().tan();
    let (rise, run) = if slope == 0.0 {
        (1, 0)
    } else {
        (
            font.units_per_em(),
            (-slope * font.units_per_em() as f32) as i32,
        )
    };
    let bounds = &metrics.bounds;
    let [subscript, superscript] = design.scripts;
    let script = |placement: ScriptPlacement| {
        [
            across(placement.x_size.into()),
            down(placement.y_size.into()),
            across(placement.x_offset.into()),
            down(placement.y_offset.into()),
        ]
    };
    let mut fields = vec![
        design.selection.into(),
        design.kind.into(),
        rise,
        run,
        (metrics.italic_angle * TENTHS) as i32,
        font.units_per_em(),
        down(metrics.ascender),
        down(metrics.descender),
        down(metrics.line_gap),
        down(metrics.cap_height.unwrap_or(0.0)),
        down(metrics.x_height.unwrap_or(0.0)),
        across(bounds.x_min),
        down(bounds.y_max),
        across(bounds.x_max),
        down(bounds.y_min),
        down(metrics.ascender),
        down(metrics.descender),
        down(metrics.line_gap),
        SMALLEST,
    ];
    fields.extend(script(subscript));
    fields.extend(script(superscript));
    fields.extend([
        down(metrics.strikeout_thickness),
        down(metrics.strikeout_position),
        down(metrics.underline_thickness),
        down(metrics.underline_position),
    ]);
    const FIRST: usize = EM - 5 * size_of::<i32>();
    for (index, field) in fields.into_iter().enumerate() {
        let at = FIRST + index * size_of::<i32>();
        bytes[at..at + size_of::<i32>()].copy_from_slice(&field.to_le_bytes());
    }
}

type Units<T> = SmallVec<[T; 64]>;

pub(super) fn read_units(text: User<u16>, count: u32) -> Option<Units<u16>> {
    let mut units = Units::from_elem(0, count as usize);
    let len = size_of_val(units.as_slice());
    let bytes = unsafe { std::slice::from_raw_parts_mut(units.as_mut_ptr().cast(), len) };
    copy_in(text.address(), bytes).ok()?;
    Some(units)
}

const EXTENT_OF_GLYPHS: u32 = 1;

fn unit_widths(dc: u32, units: &[u16], is_glyphs: bool) -> Option<(Arc<Font>, Units<i32>)> {
    let drawing = gdi()?.attributes(dc)?;
    let font = gdi()?.font_for(&drawing)?;
    let (ruler, spacing) = (Ruler::new(&font), Spacing::new(&drawing));
    let widths = if is_glyphs {
        units
            .iter()
            .map(|unit| ruler.x(font.advance(font.glyph_by_id(*unit))) + spacing.after(0))
            .collect()
    } else {
        if units.iter().all(|unit| !(0xd800..0xe000).contains(unit)) {
            let letters = units.iter().map(|unit| {
                let letter = char::from_u32((*unit).into()).unwrap_or_default();
                ruler.x(font.letter(letter).1) + spacing.after(*unit)
            });
            let widths = letters.collect();
            return Some((font, widths));
        }
        char::decode_utf16(units.iter().copied())
            .flat_map(|letter| {
                let letter = letter.unwrap_or(char::REPLACEMENT_CHARACTER);
                let unit = letter.encode_utf16(&mut [0; 2])[0];
                let width = ruler.x(font.letter(letter).1) + spacing.after(unit);
                std::iter::once(width).chain((1..letter.len_utf16()).map(|_| 0))
            })
            .collect()
    };
    Some((font, widths))
}

pub(crate) fn text_extent(
    dc: u32,
    text: User<u16>,
    count: u32,
    to: User<Point>,
    flags: u32,
) -> bool {
    let Some(units) = read_units(text, count) else {
        return false;
    };
    let Some((font, widths)) = unit_widths(dc, &units, flags & EXTENT_OF_GLYPHS != 0) else {
        return false;
    };
    let extent = Point {
        x: widths.iter().sum(),
        y: Ruler::new(&font).y(font.height()),
    };
    to.write(extent).is_ok()
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn text_extent_within(
    dc: u32,
    text: User<u16>,
    count: u32,
    limit: u32,
    fitting: User<u32>,
    ends: User<i32>,
    to: User<Point>,
    flags: u32,
) -> bool {
    let Some(units) = read_units(text, count) else {
        return false;
    };
    let Some((font, widths)) = unit_widths(dc, &units, flags & EXTENT_OF_GLYPHS != 0) else {
        return false;
    };
    let (mut at, mut fit) = (0, 0);
    for (index, width) in widths.iter().enumerate() {
        at += width;
        let fits = i64::from(at) <= i64::from(limit) || fitting.is_null();
        if fits {
            fit = index as u32 + 1;
        }
        if (fits || fitting.is_null())
            && let Some(ends) = ends.given()
            && ends.at(index).write(at).is_err()
        {
            return false;
        }
    }
    if let Some(fitting) = fitting.given()
        && fitting.write(fit).is_err()
    {
        return false;
    }
    let extent = Point {
        x: at,
        y: Ruler::new(&font).y(font.height()),
    };
    to.write(extent).is_ok()
}

pub(super) fn measure(dc: u32, units: &[u16]) -> Option<(Units<i32>, i32)> {
    let (font, widths) = unit_widths(dc, units, false)?;
    Some((widths, Ruler::new(&font).y(font.height())))
}

fn letters(first: u32, count: u32, given: User<u16>) -> Option<Units<u16>> {
    match given.given() {
        Some(given) => read_units(given, count),
        None => Some((first..first + count).map(|unit| unit as u16).collect()),
    }
}

fn glyph_for(font: &Font, unit: u16, is_glyph: bool) -> super::font::Glyph {
    if is_glyph {
        font.glyph_by_id(unit)
    } else {
        font.glyph(char::from_u32(unit.into()).unwrap_or(char::REPLACEMENT_CHARACTER))
    }
}

pub(crate) fn letter_widths(
    dc: u32,
    first: u32,
    count: u32,
    given: User<u16>,
    flags: u32,
    to: User<u32>,
) -> bool {
    const ARE_WHOLE: u32 = 2;
    const ARE_GLYPHS: u32 = 8;
    const FRACTION_OF_UNIT: f32 = 1.0 / 16.0;
    let (Some(font), Some(letters)) = (font_of(dc), letters(first, count, given)) else {
        return false;
    };
    let widths: Vec<u32> = letters
        .iter()
        .map(|unit| {
            let width = font.advance(glyph_for(&font, *unit, flags & ARE_GLYPHS != 0));
            let width = Ruler::new(&font).x(width);
            if flags & ARE_WHOLE != 0 {
                width as u32
            } else {
                (width as f32 * FRACTION_OF_UNIT).to_bits()
            }
        })
        .collect();
    to.write_all(&widths).is_ok()
}

pub(crate) fn letter_spaces(
    dc: u32,
    first: u32,
    count: u32,
    given: User<u16>,
    flags: u32,
    to: User<[u32; 3]>,
) -> bool {
    const ARE_WHOLE: u32 = 1;
    const ARE_GLYPHS: u32 = 2;
    let (Some(font), Some(letters)) = (font_of(dc), letters(first, count, given)) else {
        return false;
    };
    let spaces: Vec<[u32; 3]> = letters
        .iter()
        .map(|unit| {
            let glyph = glyph_for(&font, *unit, flags & ARE_GLYPHS != 0);
            let mask = font.mask(glyph);
            let advance = font.advance(glyph);
            let parts = [mask.left, mask.width, advance - mask.left - mask.width];
            let parts = parts.map(|part| Ruler::new(&font).x(part));
            if flags & ARE_WHOLE != 0 {
                parts.map(|part| part as u32)
            } else {
                parts.map(|part| (part as f32).to_bits())
            }
        })
        .collect();
    to.write_all(&spaces).is_ok()
}

pub(crate) fn glyph_indices(
    dc: u32,
    text: User<u16>,
    count: u32,
    to: User<u16>,
    flags: u32,
) -> u32 {
    const MARKS_MISSING: u32 = 1;
    const FAILED: u32 = u32::MAX;
    let (Some(font), Some(units)) = (font_of(dc), read_units(text, count)) else {
        return FAILED;
    };
    let glyphs: Vec<u16> = units
        .iter()
        .map(|unit| {
            let letter = char::from_u32((*unit).into()).unwrap_or(char::REPLACEMENT_CHARACTER);
            match font.first_glyph(letter) {
                0 if flags & MARKS_MISSING != 0 => u16::MAX,
                glyph => glyph,
            }
        })
        .collect();
    match to.write_all(&glyphs) {
        Ok(()) => count,
        Err(_) => FAILED,
    }
}

pub(crate) fn text_face(dc: u32, capacity: i32, to: User<u16>, _is_alias: bool) -> i32 {
    let Some(font) = font_of(dc) else {
        return 0;
    };
    let mut name = font.wanted.face_name();
    if name.is_empty() {
        name = font.family();
    }
    let len = name.encode_utf16().count() as i32 + 1;
    if to.is_null() {
        return len;
    }
    crate::text::write_terminated(to.address(), capacity.max(0) as usize, &name, false)
        .map_or(0, |written| written as i32 + 1)
}

pub(crate) fn text_charset(dc: u32, signature: User<[u32; 6]>, _flags: u32) -> u32 {
    let Some(font) = font_of(dc) else {
        return system_charset().into();
    };
    if let Some(signature) = signature.given() {
        let coverage = font.first_face().map(|face| face.coverage);
        let _ = signature.write(coverage.unwrap_or_default());
    }
    metrics_of(&font).charset.into()
}

pub(crate) fn kerning_pairs(dc: u32, count: u32, to: User<[u16; 4]>) -> u32 {
    let Some(font) = font_of(dc) else {
        return 0;
    };
    let ruler = Ruler::new(&font);
    let pairs: Vec<[u16; 4]> = font
        .kerning()
        .into_iter()
        .map(|(left, right, by)| {
            let [low, second, third, high] = ruler.x(by).to_le_bytes();
            [
                left,
                right,
                u16::from_le_bytes([low, second]),
                u16::from_le_bytes([third, high]),
            ]
        })
        .collect();
    if to.is_null() {
        return pairs.len() as u32;
    }
    let shown = &pairs[..pairs.len().min(count as usize)];
    match to.write_all(shown) {
        Ok(()) => shown.len() as u32,
        Err(_) => 0,
    }
}

pub(crate) fn rasterizer_status(to: User<[u16; 4]>, _len: u32) -> bool {
    const LEN: u16 = 6;
    const HAS_TRUETYPE: u16 = 3;
    to.cast::<[u16; 3]>()
        .write([LEN, HAS_TRUETYPE, system_language()])
        .is_ok()
}

const ERROR_SUCCESS: u32 = 0;
const ERROR_INVALID_PARAMETER: u32 = 87;
const ERROR_INSUFFICIENT_BUFFER: u32 = 122;
const ERROR_NOACCESS: u32 = 998;

fn told<T>(given: Result<T, NtStatus>) -> u32 {
    given.map_or(ERROR_NOACCESS, |_| ERROR_SUCCESS)
}

fn font_by_identity(identity: u32) -> Option<Arc<Font>> {
    fonts().by_identity(identity)
}

pub(crate) fn file_information(
    identity: u32,
    _index: u32,
    to: User<u8>,
    room: u64,
    needed: User<u64>,
) -> u32 {
    const DRIVES: &str = "\\??\\";
    let font = font_by_identity(identity);
    let Some((path, data)) = font.as_deref().and_then(Font::file) else {
        return ERROR_INVALID_PARAMETER;
    };
    let is_in_memory = path.as_os_str().is_empty();
    let (written, path) = if is_in_memory {
        (0, String::new())
    } else {
        let written = written_at(path).unwrap_or_default();
        (written, format!("{DRIVES}{}", windows_path(path)))
    };
    let mut bytes = written.to_le_bytes().to_vec();
    bytes.extend((data.len() as u64).to_le_bytes());
    bytes.extend(path.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
    if let Some(needed) = needed.given() {
        let _ = needed.write(bytes.len() as u64);
    }
    if (room as usize) < bytes.len() {
        return ERROR_INSUFFICIENT_BUFFER;
    }
    told(to.write_all(&bytes))
}

pub(crate) fn file_data(
    identity: u32,
    _index: u32,
    offset: User<u64>,
    to: User<u8>,
    len: u64,
) -> u32 {
    let Ok(offset) = offset.read() else {
        return ERROR_NOACCESS;
    };
    let font = font_by_identity(identity);
    let part = font.as_deref().and_then(Font::file).and_then(|(_, data)| {
        let offset = offset as usize;
        data.get(offset..offset.checked_add(len as usize)?)
    });
    part.map_or(ERROR_INVALID_PARAMETER, |part| told(to.write_all(part)))
}

pub(crate) fn dc_charset(dc: u32) -> u32 {
    let page = font_of(dc).map(|font| page_of(font.wanted.charset));
    let page = page.unwrap_or_else(|| code_page().number());
    let charset = text_charset(dc, User::new(0), 0) << 16 | u32::from(page);
    if let Some(dc) = gdi().and_then(|gdi| gdi.dc(dc)) {
        let _ = dc.lock().keep_charset(charset);
    }
    charset
}

pub(crate) fn font_data(dc: u32, tag: u32, offset: u32, to: User<u8>, len: u32) -> u32 {
    const FAILED: u32 = u32::MAX;
    let Some(font) = font_of(dc) else {
        return FAILED;
    };
    let Some(data) = font.table(tag.to_le_bytes()) else {
        return FAILED;
    };
    let Some(rest) = data.get(offset as usize..) else {
        return FAILED;
    };
    if to.is_null() || len == 0 {
        return data.len() as u32;
    }
    let len = rest.len().min(len as usize);
    match copy_out(to.address(), &rest[..len]) {
        Ok(()) => len as u32,
        Err(_) => FAILED,
    }
}

pub(crate) fn font_ranges(dc: u32, to: User<u32>) -> u32 {
    let Some(font) = font_of(dc) else {
        return 0;
    };
    let ranges = font.ranges();
    let len = 16 + ranges.len() * 4;
    if to.is_null() {
        return len as u32;
    }
    let total: u32 = ranges.iter().map(|range| range >> 16).sum();
    let mut words = vec![len as u32, 0, total, ranges.len() as u32];
    words.extend(ranges);
    if to.write_all(&words).is_ok() {
        len as u32
    } else {
        0
    }
}

pub(crate) fn font_realization(dc: u32, to: User<u32>) -> bool {
    const SCALABLE: u32 = 0x3;
    const FILE_COUNT: u32 = 1;
    let Some(font) = font_of(dc) else {
        return false;
    };
    let Ok(len) = to.read() else {
        return false;
    };
    const LEN: usize = 0x32c;
    let mut words = [0; LEN / size_of::<u32>()];
    let (index, changes) = font.origin();
    words[..6].copy_from_slice(&[
        len,
        SCALABLE,
        font.identity(),
        font.identity(),
        FILE_COUNT,
        u32::from(index) | u32::from(changes) << 16,
    ]);
    let count = (len as usize / size_of::<u32>()).min(words.len());
    to.write_all(&words[..count]).is_ok()
}

pub(crate) fn char_width_info(dc: u32, to: User<[i32; 3]>) -> bool {
    font_of(dc).is_some() && to.write([0, 0, 0]).is_ok()
}

pub(crate) fn font_enumeration(_kind: u32) -> u32 {
    0
}

pub(crate) fn font_association(_query: u32) -> u32 {
    0
}
