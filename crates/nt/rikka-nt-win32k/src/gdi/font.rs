use rikka_encoding::from_utf16_bytes_lossy;
use rikka_nt_files::MappedFile;
use std::collections::HashMap;
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, LazyLock, OnceLock};

use rikka_nt_abi::Plain;
use rikka_nt_kernel::subsystem::{host_path, registry_values, system_language, windows_file};
use rikka_nt_shared::{Mutex, Private};
use rikka_text_font::{
    Font as Face, FontFile, FontMetrics, GlyphId, Location, NameId, OutlineScratch, OutlineSink,
    ScriptPlacement, Synthesis, Tag, windows_language,
};
use rikka_text_raster::{GlyphImage, GlyphRequest, PreparedOutline, Rasterizer};
use rikka_types::Point as Spot;
use rikka_vector::{Area, Bounds, Contours, FillRule, Path as DevicePath, Transform};

use super::pages::Pages;
use super::tint;

const FONT_LIST: &str =
    "\\REGISTRY\\MACHINE\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Fonts";
const SUBSTITUTES: &str =
    "\\REGISTRY\\MACHINE\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\FontSubstitutes";
const LINKS: &str =
    "\\REGISTRY\\MACHINE\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\FontLink\\SystemLink";
const FALLBACK_FACES: [&str; 4] = ["Yu Gothic UI", "MS UI Gothic", "Segoe UI", "Arial"];
const SIGNS: (&str, &str) = ("marlett", "marlett.ttf");
const FACE_NAME_LEN: usize = 32;
const BOLD_FROM: i32 = 600;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(C)]
pub(crate) struct LogFont {
    pub(crate) height: i32,
    pub(crate) width: i32,
    pub(crate) escapement: i32,
    pub(crate) orientation: i32,
    pub(crate) weight: i32,
    pub(crate) is_italic: u8,
    pub(crate) is_underlined: u8,
    pub(crate) is_struck_out: u8,
    pub(crate) charset: u8,
    pub(crate) out_precision: u8,
    pub(crate) clip_precision: u8,
    pub(crate) quality: u8,
    pub(crate) pitch_and_family: u8,
    pub(crate) face: [u16; FACE_NAME_LEN],
}

unsafe impl Plain for LogFont {}

impl LogFont {
    pub(crate) fn new(height: i32, face: &str) -> Self {
        let mut name = [0; FACE_NAME_LEN];
        for (slot, unit) in name.iter_mut().zip(face.encode_utf16()) {
            *slot = unit;
        }
        Self {
            height,
            width: 0,
            escapement: 0,
            orientation: 0,
            weight: 400,
            is_italic: 0,
            is_underlined: 0,
            is_struck_out: 0,
            charset: 1,
            out_precision: 0,
            clip_precision: 0,
            quality: 0,
            pitch_and_family: 0,
            face: name,
        }
    }

    pub(crate) fn face_name(&self) -> String {
        let len = self.face.iter().position(|&unit| unit == 0);
        String::from_utf16_lossy(&self.face[..len.unwrap_or(FACE_NAME_LEN)])
    }
}

#[derive(Debug)]
pub(super) struct LoadedFace {
    family: String,
    families: Vec<String>,
    pub(super) names: [String; 2],
    pub(super) weight: u16,
    pub(super) is_bold: bool,
    pub(super) is_italic: bool,
    pub(super) coverage: [u32; 6],
    face: Face<'static>,
    file: PathBuf,
    data: &'static [u8],
    index: u16,
}

impl LoadedFace {
    pub(super) fn is_named(&self, family: &str) -> bool {
        self.is_of(&folded(family))
    }

    pub(super) fn design_height(&self) -> i32 {
        self.face.units_per_em().into()
    }

    fn is_of(&self, key: &str) -> bool {
        self.families.iter().any(|family| folded(family) == key)
    }

    pub(super) fn family(&self) -> &str {
        &self.family
    }

    pub(super) fn charsets(&self) -> Vec<u8> {
        const ANSI: u8 = 0;
        const SYMBOL: u8 = 2;
        const CODE_PAGES: [(u32, u8); 14] = [
            (0, ANSI),
            (1, 238),
            (2, 204),
            (3, 161),
            (4, 162),
            (5, 177),
            (6, 178),
            (7, 186),
            (8, 163),
            (16, 222),
            (17, 128),
            (18, 134),
            (19, 129),
            (20, 136),
        ];
        let pages = self.coverage[4];
        if self.signs().is_some() {
            return vec![SYMBOL];
        }
        let known = CODE_PAGES.iter().filter(|(bit, _)| pages & 1 << bit != 0);
        let found: Vec<u8> = known.map(|(_, charset)| *charset).collect();
        if found.is_empty() { vec![ANSI] } else { found }
    }

    pub(super) fn signs(&self) -> Option<[u16; 2]> {
        const IS_SYMBOL: u32 = 1 << 31;
        if self.coverage[4] & IS_SYMBOL == 0 {
            return None;
        }
        let os2 = self.face.os2()?;
        Some([os2.first_char_index(), os2.last_char_index()])
    }

    fn is_fixed_pitch(&self) -> bool {
        self.face.post().is_some_and(|post| post.is_fixed_pitch())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Wanted {
    font: LogFont,
    units: [u32; 2],
    way: [u32; 4],
}

impl Wanted {
    pub(crate) fn new(font: LogFont, units: (f32, f32), world: &Transform) -> Self {
        if world.is_identity() {
            return Self {
                font,
                units: [units.0, units.1].map(f32::to_bits),
                way: [1.0, 0.0, 0.0, 1.0].map(f32::to_bits),
            };
        }
        let along = world.xx.hypot(world.yx).max(f32::MIN_POSITIVE);
        let down = world.xy.hypot(world.yy).max(f32::MIN_POSITIVE);
        let way = [
            world.xx / along,
            world.yx / along,
            world.xy / down,
            world.yy / down,
        ];
        Self {
            font,
            units: [units.0, units.1].map(f32::to_bits),
            way: way.map(f32::to_bits),
        }
    }
}

impl From<LogFont> for Wanted {
    fn from(font: LogFont) -> Self {
        Self::new(font, (1.0, 1.0), &Transform::IDENTITY)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LineMetrics {
    pub(crate) ascent: i32,
    pub(crate) descent: i32,
    pub(crate) internal_leading: i32,
    pub(crate) external_leading: i32,
    pub(crate) average_width: i32,
    pub(crate) maximum_width: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Glyph {
    face: usize,
    pub(crate) id: u16,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Design {
    pub(super) scale: (f32, f32),
    pub(super) metrics: FontMetrics,
    pub(super) panose: [u8; 10],
    pub(super) selection: u16,
    pub(super) kind: u16,
    pub(super) scripts: [ScriptPlacement; 2],
}

struct Tracer {
    path: DevicePath,
    way: Transform,
}

impl Tracer {
    fn at(&self, x: f32, y: f32) -> Spot {
        self.way.apply(Spot::new(x, y))
    }
}

impl OutlineSink for Tracer {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path.move_to(self.at(x, y));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.path.line_to(self.at(x, y));
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.path.quad_to(self.at(x1, y1), self.at(x, y));
    }

    fn cubic_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.path
            .cubic_to(self.at(x1, y1), self.at(x2, y2), self.at(x, y));
    }

    fn close(&mut self) {
        self.path.close();
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Mask {
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) coverage: Vec<u8>,
}

pub(super) fn fill(path: &DevicePath) -> Mask {
    const TOLERANCE: f32 = 0.1;
    const MOST_PIXELS: usize = 1 << 24;
    FILLER.with_borrow_mut(|filler| {
        if filler
            .flatten(path, &Transform::IDENTITY, TOLERANCE)
            .is_err()
        {
            return Mask::default();
        }
        let Some(bounds) = filler.bounds().filter(Bounds::is_solid) else {
            return Mask::default();
        };
        let (left, top) = (bounds.x_min.floor() as i32, bounds.y_min.floor() as i32);
        let area = Area {
            left,
            top,
            width: (bounds.x_max.ceil() as i32 - left) as u32,
            height: (bounds.y_max.ceil() as i32 - top) as u32,
        };
        if area.pixels() > MOST_PIXELS {
            return Mask::default();
        }
        let mut covered = vec![0.0; area.pixels()];
        let filled = filler.coverage(FillRule::NonZero, Contours::Overlapping, area, &mut covered);
        if filled.is_err() {
            return Mask::default();
        }
        let coverage = covered
            .iter()
            .map(|part| (part * f32::from(u8::MAX)).round() as u8)
            .collect();
        Mask {
            left: area.left,
            top: -area.top,
            width: area.width as i32,
            height: area.height as i32,
            coverage,
        }
    })
}

#[derive(Debug)]
pub(crate) struct Font {
    identity: u32,
    pub(crate) wanted: LogFont,
    faces: Vec<Arc<LoadedFace>>,
    scale: f32,
    stretch: f32,
    units: (f32, f32),
    way: Option<Transform>,
    pub(crate) line: LineMetrics,
    synthesis: Synthesis,
    letters: Pages<(Glyph, i32)>,
    masks: Vec<Pages<Mask>>,
}

#[derive(Debug, Default)]
struct Catalog {
    substitutes: HashMap<String, String>,
    links: HashMap<String, Vec<String>>,
}

#[derive(Debug, Default)]
pub(crate) struct Fonts {
    catalog: OnceLock<Catalog>,
    loaded: Mutex<HashMap<String, Vec<Arc<LoadedFace>>>>,
    realized: Mutex<HashMap<Wanted, Arc<Font>>>,
    all: OnceLock<Vec<Arc<LoadedFace>>>,
    added: Mutex<Vec<Added>>,
    round: AtomicU32,
}

struct Last {
    round: u32,
    wanted: Wanted,
    font: Arc<Font>,
}

#[derive(Debug)]
struct Added {
    source: Source,
    faces: Vec<Arc<LoadedFace>>,
    is_listed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    File(PathBuf),
    Memory(u32),
}

pub(crate) fn fonts() -> &'static Fonts {
    static FONTS: LazyLock<Fonts> = LazyLock::new(Fonts::default);
    &FONTS
}

fn folded(name: &str) -> String {
    name.trim_start_matches('@')
        .chars()
        .flat_map(char::to_lowercase)
        .collect()
}

fn text(data: &[u8]) -> String {
    from_utf16_bytes_lossy(data)
        .trim_end_matches('\0')
        .to_owned()
}

fn map_for_good(path: &Path) -> io::Result<&'static [u8]> {
    let mapped: &'static MappedFile = Box::leak(Box::new(MappedFile::new(&File::open(path)?)?));
    Ok(mapped.as_ref())
}

const COLLECTION: &[u8; 4] = b"ttcf";

fn path_of(file: &str) -> PathBuf {
    if file.contains('\\') {
        host_path(file)
    } else {
        windows_file(&format!("Fonts\\{file}"))
    }
}

fn read_file(path: &Path) -> Vec<Arc<LoadedFace>> {
    map_for_good(path).map_or_else(|_| Vec::new(), |bytes| read_faces(bytes, path))
}

fn read_faces(data: &'static [u8], path: &Path) -> Vec<Arc<LoadedFace>> {
    const REGULAR: u16 = 400;
    const ENGLISH: &str = "en-US";
    let language = windows_language(system_language()).unwrap_or(ENGLISH);
    let Ok(file) = FontFile::new(data) else {
        return Vec::new();
    };
    file.faces()
        .enumerate()
        .filter_map(|(index, face)| Some((index as u16, face.ok()?)))
        .map(|(index, face)| {
            let names = face.name();
            let mut families: Vec<String> = names
                .into_iter()
                .flat_map(|names| names.records())
                .filter(|record| record.name_id == NameId::FAMILY && record.is_decodable())
                .map(|record| record.to_string())
                .collect();
            families.sort();
            families.dedup();
            let name = |identifier: NameId| {
                names
                    .and_then(|names| names.localized(identifier, language))
                    .unwrap_or_default()
            };
            let os2 = face.os2();
            let selection = os2.map(|os2| os2.selection());
            let has = |bit: u16| selection.is_some_and(|selection| selection.contains(bit));
            Arc::new(LoadedFace {
                family: name(NameId::FAMILY),
                families,
                names: [name(NameId::FULL_NAME), name(NameId::SUBFAMILY)],
                weight: os2.map_or(REGULAR, |os2| os2.weight_class()),
                is_bold: has(rikka_text_font::Selection::BOLD),
                is_italic: has(rikka_text_font::Selection::ITALIC),
                coverage: coverage_of(&face),
                face,
                file: path.to_owned(),
                data,
                index,
            })
        })
        .collect()
}

fn coverage_of(face: &Face<'_>) -> [u32; 6] {
    const UNICODE_AT: usize = 42;
    const CODE_PAGES_AT: usize = 78;
    const LATIN: u32 = 1;
    let table = face.table(Tag::new(b"OS/2")).unwrap_or_default();
    let word = |at: usize| {
        let bytes = table.get(at..at + 4).and_then(|bytes| bytes.first_chunk());
        bytes.map(|bytes| u32::from_be_bytes(*bytes))
    };
    [
        word(UNICODE_AT).unwrap_or(LATIN),
        word(UNICODE_AT + 4).unwrap_or(0),
        word(UNICODE_AT + 8).unwrap_or(0),
        word(UNICODE_AT + 12).unwrap_or(0),
        word(CODE_PAGES_AT).unwrap_or(LATIN),
        word(CODE_PAGES_AT + 4).unwrap_or(0),
    ]
}

impl Fonts {
    fn catalog(&self) -> &Catalog {
        self.catalog.get_or_init(|| {
            let mut catalog = Catalog::default();
            for (name, _, data) in registry_values(SUBSTITUTES) {
                let target = text(&data);
                let family = target.split(',').next().unwrap_or_default().to_owned();
                catalog.substitutes.insert(folded(&name), family);
            }
            for (name, _, data) in registry_values(LINKS) {
                let families = text(&data)
                    .split('\0')
                    .filter_map(|link| link.split(',').nth(1))
                    .map(str::to_owned)
                    .collect();
                catalog.links.insert(folded(&name), families);
            }
            catalog
        })
    }

    fn files_of(family: &str) -> Vec<String> {
        let family = folded(family);
        if family == SIGNS.0 {
            return vec![SIGNS.1.to_owned()];
        }
        registry_values(FONT_LIST)
            .into_iter()
            .filter(|(name, _, _)| folded(name).contains(&family))
            .map(|(_, _, data)| text(&data))
            .collect()
    }

    fn family(&self, family: &str) -> Vec<Arc<LoadedFace>> {
        let key = folded(family);
        if let Some(faces) = self.loaded.lock().get(&key) {
            return faces.clone();
        }
        let added: Vec<Arc<LoadedFace>> = {
            let added = self.added.lock();
            added.iter().flat_map(|added| added.faces.clone()).collect()
        };
        let mut faces: Vec<_> = added.into_iter().filter(|face| face.is_of(&key)).collect();
        faces.extend(
            Self::files_of(family)
                .iter()
                .flat_map(|file| read_file(&path_of(file)))
                .filter(|face| face.is_of(&key)),
        );
        if faces.is_empty() {
            faces.extend(self.all().iter().filter(|face| face.is_of(&key)).cloned());
        }
        self.loaded.lock().insert(key, faces.clone());
        faces
    }

    fn all(&self) -> &[Arc<LoadedFace>] {
        self.all.get_or_init(|| {
            let mut files: Vec<PathBuf> = registry_values(FONT_LIST)
                .into_iter()
                .map(|(_, _, data)| path_of(&text(&data)))
                .chain([path_of(SIGNS.1)])
                .collect();
            files.sort();
            files.dedup();
            files.iter().flat_map(|file| read_file(file)).collect()
        })
    }

    pub(super) fn faces_of(&self, path: &Path) -> Vec<Arc<LoadedFace>> {
        read_file(path)
    }

    pub(super) fn listed(&self) -> Vec<Arc<LoadedFace>> {
        let mut faces = self.all().to_vec();
        let added = self.added.lock();
        let shown = added.iter().filter(|added| added.is_listed);
        faces.extend(shown.flat_map(|added| added.faces.clone()));
        faces
    }

    fn forget_choices(&self) {
        self.loaded.lock().clear();
        self.realized.lock().clear();
        self.round.fetch_add(1, Ordering::Release);
    }

    pub(crate) fn add_file(&self, path: PathBuf, is_listed: bool) -> u32 {
        let faces = read_file(&path);
        self.add(Source::File(path), faces, is_listed)
    }

    pub(crate) fn add_memory(&self, data: Vec<u8>, handle: u32) -> u32 {
        let faces = read_faces(data.leak(), Path::new(""));
        self.add(Source::Memory(handle), faces, false)
    }

    fn add(&self, source: Source, faces: Vec<Arc<LoadedFace>>, is_listed: bool) -> u32 {
        let count = faces.len() as u32;
        if count > 0 {
            self.added.lock().push(Added {
                source,
                faces,
                is_listed,
            });
            self.forget_choices();
        }
        count
    }

    pub(crate) fn remove(&self, source: &Source) -> bool {
        let is_known = {
            let mut added = self.added.lock();
            let index = added.iter().rposition(|added| added.source == *source);
            index.map(|index| added.remove(index)).is_some()
        };
        if is_known {
            self.forget_choices();
        }
        is_known
    }

    pub(super) fn substitutes(&self) -> impl Iterator<Item = (&String, &String)> {
        self.catalog().substitutes.iter()
    }

    fn pick(&self, family: &str, is_bold: bool, is_italic: bool) -> Option<Arc<LoadedFace>> {
        let catalog = self.catalog();
        let family = catalog
            .substitutes
            .get(&folded(family))
            .map_or(family, String::as_str);
        self.family(family)
            .into_iter()
            .min_by_key(|face| (face.is_bold != is_bold, face.is_italic != is_italic))
    }

    pub(super) fn at_design_size(&self, face: &LoadedFace, wanted: LogFont) -> Font {
        let mut wanted = wanted;
        wanted.height = -i32::from(face.face.units_per_em());
        let own = LoadedFace {
            family: face.family.clone(),
            families: face.families.clone(),
            names: face.names.clone(),
            file: face.file.clone(),
            ..*face
        };
        Font::new(wanted.into(), vec![Arc::new(own)], false, false)
    }

    pub(super) fn by_identity(&self, identity: u32) -> Option<Arc<Font>> {
        let realized = self.realized.lock();
        let found = realized.values().find(|font| font.identity() == identity);
        found.cloned()
    }

    pub(crate) fn realize(&self, wanted: impl Into<Wanted>) -> Arc<Font> {
        const MOST: usize = 256;
        let wanted = wanted.into();
        let round = self.round.load(Ordering::Acquire);
        let last = LAST.with_borrow(|last| {
            let last = last.as_ref().filter(|last| last.round == round);
            let last = last.filter(|last| last.wanted == wanted);
            last.map(|last| last.font.clone())
        });
        if let Some(font) = last {
            return font;
        }
        let note = |font: Arc<Font>| {
            LAST.set(Some(Last {
                round,
                wanted,
                font: font.clone(),
            }));
            font
        };
        if let Some(font) = self.realized.lock().get(&wanted) {
            return note(font.clone());
        }
        let _private = Private::enter();
        let font = Arc::new(self.find(wanted));
        let mut realized = self.realized.lock();
        if realized.len() >= MOST {
            realized.clear();
        }
        realized.insert(wanted, font.clone());
        note(font)
    }

    fn find(&self, asked: Wanted) -> Font {
        let wanted = asked.font;
        let (is_bold, is_italic) = (wanted.weight >= BOLD_FROM, wanted.is_italic != 0);
        let name = wanted.face_name();
        let mut families = vec![name.clone()];
        families.extend(
            self.catalog()
                .links
                .get(&folded(&name))
                .cloned()
                .unwrap_or_default(),
        );
        families.extend(FALLBACK_FACES.map(str::to_owned));
        let mut faces: Vec<Arc<LoadedFace>> = Vec::new();
        for family in families {
            if let Some(face) = self.pick(&family, is_bold, is_italic)
                && !faces.iter().any(|known| Arc::ptr_eq(known, &face))
            {
                faces.push(face);
            }
        }
        Font::new(asked, faces, is_bold, is_italic)
    }
}

thread_local! {
    static LAST: std::cell::RefCell<Option<Last>> = const { std::cell::RefCell::new(None) };
    static RASTERIZER: std::cell::RefCell<Rasterizer> =
        std::cell::RefCell::new(Rasterizer::new());
    static FILLER: std::cell::RefCell<rikka_vector::Rasterizer> =
        std::cell::RefCell::new(rikka_vector::Rasterizer::new());
}

static IDENTITIES: AtomicU32 = AtomicU32::new(1);

impl Font {
    fn new(asked: Wanted, faces: Vec<Arc<LoadedFace>>, is_bold: bool, is_italic: bool) -> Self {
        const TENTHS: f32 = 10.0;
        let wanted = asked.font;
        let [along, down] = asked.units.map(f32::from_bits);
        let [xx, yx, xy, yy] = asked.way.map(f32::from_bits);
        let way = Transform::rotate(-(wanted.escapement as f32) / TENTHS)
            .then(Transform::new(xx, yx, xy, yy, 0.0, 0.0));
        let is_upright = asked.way == Wanted::from(wanted).way && wanted.escapement == 0;
        let mut stretch = along / down;
        let mut line = LineMetrics::default();
        let mut scale = 0.0;
        let mut synthesis = Synthesis::default();
        if let Some(first) = faces.first() {
            let face = &first.face;
            let em = f32::from(face.units_per_em());
            let os2 = face.os2();
            let metrics = face.metrics(&Location::default());
            let win = os2.and_then(|os2| Some((os2.win_ascent()?, os2.win_descent()?)));
            let (ascent, descent) = win.map_or(
                (metrics.ascender, -metrics.descender),
                |(ascent, descent)| (ascent.into(), descent.into()),
            );
            let height = if wanted.height == 0 {
                -12.0
            } else {
                wanted.height as f32 * down
            };
            let pixels_per_em = if height < 0.0 {
                -height
            } else {
                height * em / (ascent + descent)
            };
            scale = pixels_per_em / em;
            let average = os2.map_or(em / 2.0, |os2| f32::from(os2.average_char_width()));
            if wanted.width != 0 {
                stretch = wanted.width.unsigned_abs() as f32 * along / (average * scale);
            }
            line = LineMetrics {
                ascent: (ascent * scale).round() as i32,
                descent: (descent * scale).round() as i32,
                internal_leading: 0,
                external_leading: 0,
                average_width: (average * scale * stretch).round().max(1.0) as i32,
                maximum_width: (em * scale * stretch * 2.0).round() as i32,
            };
            line.internal_leading =
                (line.ascent + line.descent - pixels_per_em.round() as i32).max(0);
            let gap =
                metrics.line_gap - ((ascent + descent) - (metrics.ascender - metrics.descender));
            line.external_leading = (gap * scale).round().max(0.0) as i32;
            synthesis = Synthesis {
                bold: is_bold && !first.is_bold,
                oblique: is_italic && !first.is_italic,
            };
        }
        Self {
            identity: IDENTITIES.fetch_add(1, Ordering::Relaxed),
            wanted,
            letters: Pages::default(),
            masks: faces.iter().map(|_| Pages::default()).collect(),
            faces,
            scale,
            stretch,
            units: (along, down),
            way: (!is_upright).then_some(way),
            line,
            synthesis,
        }
    }

    pub(crate) fn height(&self) -> i32 {
        self.line.ascent + self.line.descent
    }

    pub(crate) fn units(&self) -> (f32, f32) {
        self.units
    }

    pub(crate) fn is_upright(&self) -> bool {
        self.way.is_none()
    }

    pub(crate) fn turned(&self, at: Spot) -> Spot {
        self.way.map_or(at, |way| way.apply(at))
    }

    pub(super) fn first_face(&self) -> Option<&LoadedFace> {
        self.faces.first().map(Arc::as_ref)
    }

    pub(crate) fn is_fixed_pitch(&self) -> bool {
        self.first_face().is_some_and(LoadedFace::is_fixed_pitch)
    }

    pub(super) fn design(&self) -> Option<Design> {
        let face = &self.faces.first()?.face;
        let os2 = face.os2()?;
        const KIND_AT: usize = 8;
        let kind = face
            .table(Tag::new(b"OS/2"))
            .and_then(|table| table.get(KIND_AT..KIND_AT + 2)?.first_chunk().copied());
        Some(Design {
            scale: (self.scale * self.stretch, self.scale),
            metrics: face.metrics(&Location::default()),
            panose: os2.panose(),
            selection: os2.selection().0,
            kind: kind.map_or(0, u16::from_be_bytes),
            scripts: [os2.subscript(), os2.superscript()],
        })
    }

    pub(crate) fn units_per_em(&self) -> i32 {
        self.faces
            .first()
            .map_or(0, |face| face.face.units_per_em().into())
    }

    pub(crate) fn identity(&self) -> u32 {
        self.identity
    }

    pub(super) fn origin(&self) -> (u16, u16) {
        const BOLD: u16 = 1;
        const ITALIC: u16 = 2;
        let mut changes = 0;
        if self.synthesis.bold {
            changes |= BOLD;
        }
        if self.synthesis.oblique {
            changes |= ITALIC;
        }
        let index = self.faces.first().map_or(0, |face| face.index);
        (index, changes)
    }

    pub(crate) fn first_glyph(&self, letter: char) -> u16 {
        self.faces
            .first()
            .and_then(|face| face.face.charmap()?.map(letter as u32))
            .map_or(0, |id| id.0)
    }

    pub(crate) fn kerning(&self) -> Vec<(u16, u16, i32)> {
        const LAST: u16 = 0x3000;
        let Some(face) = self.faces.first().map(|face| &face.face) else {
            return Vec::new();
        };
        let (Some(kern), Some(map)) = (face.kern(), face.charmap()) else {
            return Vec::new();
        };
        let letters: Vec<(u16, GlyphId)> = (0x20..LAST)
            .filter_map(|unit| {
                let glyph = map.map(unit.into())?;
                (glyph.0 != 0).then_some((unit, glyph))
            })
            .collect();
        let mut pairs = Vec::new();
        for (left, first) in &letters {
            for (right, second) in &letters {
                let by = kern.horizontal_kerning(*first, *second).unwrap_or(0);
                let by = (by as f32 * self.scale * self.stretch).round() as i32;
                if by != 0 {
                    pairs.push((*left, *right, by));
                }
            }
        }
        pairs
    }

    pub(crate) fn file(&self) -> Option<(&Path, &'static [u8])> {
        let face = self.faces.first()?;
        Some((&face.file, face.data))
    }

    pub(crate) fn table(&self, tag: [u8; 4]) -> Option<&'static [u8]> {
        const WHOLE_FONT: [u8; 4] = [0; 4];
        const OFFSETS_AT: usize = 12;
        let face = self.faces.first()?;
        let is_collection = face.data.starts_with(COLLECTION);
        match &tag {
            COLLECTION => is_collection.then_some(face.data),
            &WHOLE_FONT if is_collection => {
                let offsets = face.data.get(OFFSETS_AT..)?.as_chunks().0;
                let offset = u32::from_be_bytes(*offsets.get(usize::from(face.index))?);
                face.data.get(offset as usize..)
            }
            &WHOLE_FONT => Some(face.data),
            tag => face.face.table(Tag::new(tag)),
        }
    }

    pub(crate) fn ranges(&self) -> Vec<u32> {
        const LAST: u32 = 0xffff;
        let Some(map) = self.faces.first().and_then(|face| face.face.charmap()) else {
            return Vec::new();
        };
        let mut ranges: Vec<(u32, u32)> = Vec::new();
        for unit in (0..LAST).filter(|unit| map.map(*unit).is_some_and(|id| id.0 != 0)) {
            match ranges.last_mut() {
                Some((first, count)) if *first + *count == unit => *count += 1,
                _ => ranges.push((unit, 1)),
            }
        }
        ranges
            .into_iter()
            .map(|(first, count)| count << 16 | first)
            .collect()
    }

    pub(crate) fn family(&self) -> String {
        self.faces
            .first()
            .map_or_else(|| self.wanted.face_name(), |face| face.family().to_owned())
    }

    pub(crate) fn glyph(&self, letter: char) -> Glyph {
        self.faces
            .iter()
            .enumerate()
            .find_map(|(index, face)| {
                let id = face.face.charmap()?.map(letter as u32)?;
                (id.0 != 0).then_some(Glyph {
                    face: index,
                    id: id.0,
                })
            })
            .unwrap_or(Glyph { face: 0, id: 0 })
    }

    pub(crate) fn glyph_by_id(&self, id: u16) -> Glyph {
        Glyph { face: 0, id }
    }

    fn scale_of(&self, glyph: Glyph) -> f32 {
        let em = |face: &LoadedFace| f32::from(face.face.units_per_em());
        match (self.faces.first(), self.faces.get(glyph.face)) {
            (Some(first), Some(face)) => self.scale * em(first) / em(face),
            _ => 0.0,
        }
    }

    pub(crate) fn advance(&self, glyph: Glyph) -> i32 {
        let Some(face) = self.faces.get(glyph.face) else {
            return 0;
        };
        let advance = face
            .face
            .advance_width(GlyphId(glyph.id), &Location::default())
            .unwrap_or_default();
        (advance * self.scale_of(glyph) * self.stretch).round() as i32
    }

    pub(crate) fn letter(&self, letter: char) -> (Glyph, i32) {
        let find = || {
            let glyph = self.glyph(letter);
            (glyph, self.advance(glyph))
        };
        match u16::try_from(letter) {
            Ok(unit) => *self.letters.get(unit, find),
            Err(_) => find(),
        }
    }

    pub(crate) fn mask(&self, glyph: Glyph) -> &Mask {
        const NOTHING: &Mask = &Mask {
            left: 0,
            top: 0,
            width: 0,
            height: 0,
            coverage: Vec::new(),
        };
        match self.masks.get(glyph.face) {
            Some(masks) => masks.get(glyph.id, || self.render(glyph)),
            None => NOTHING,
        }
    }

    pub(crate) fn outline(&self, glyph: Glyph) -> DevicePath {
        const LEAN: f32 = 0.25;
        let scale = self.scale_of(glyph);
        let lean = if self.synthesis.oblique { LEAN } else { 0.0 };
        let upright = Transform::new(
            scale * self.stretch,
            0.0,
            lean * scale * self.stretch,
            -scale,
            0.0,
            0.0,
        );
        let mut tracer = Tracer {
            path: DevicePath::new(),
            way: self.way.map_or(upright, |way| upright.then(way)),
        };
        if let Some(face) = self.faces.get(glyph.face) {
            let traced = face.face.outline(
                GlyphId(glyph.id),
                &Location::default(),
                &mut OutlineScratch::new(),
                &mut tracer,
            );
            if traced.is_err() {
                return DevicePath::new();
            }
        }
        tracer.path
    }

    fn render(&self, glyph: Glyph) -> Mask {
        const NOT_SMOOTHED: u8 = 3;
        const HALF: u8 = 128;
        const NEARLY_ONE: f32 = 0.005;
        let mut mask = if self.way.is_some() || (self.stretch - 1.0).abs() > NEARLY_ONE {
            fill(&self.outline(glyph))
        } else {
            self.rasterize(glyph)
        };
        if self.wanted.quality == NOT_SMOOTHED {
            for coverage in &mut mask.coverage {
                *coverage = if *coverage >= HALF { u8::MAX } else { 0 };
            }
        }
        mask.coverage.extend([0; tint::ROOM]);
        mask
    }

    fn rasterize(&self, glyph: Glyph) -> Mask {
        let Some(face) = self.faces.get(glyph.face) else {
            return Mask::default();
        };
        let pixels_per_em = self.scale_of(glyph) * f32::from(face.face.units_per_em());
        let request = GlyphRequest::new(GlyphId(glyph.id), pixels_per_em).synthesis(self.synthesis);
        let mut image = GlyphImage::new();
        let mut prepared = PreparedOutline::default();
        let rendered = RASTERIZER.with_borrow_mut(|rasterizer| {
            rasterizer.prepare_outline(
                &face.face,
                GlyphId(glyph.id),
                &Location::default(),
                &mut prepared,
            )?;
            rasterizer.render_prepared(&mut prepared, &request, &mut image)
        });
        if rendered.is_err() {
            return Mask::default();
        }
        Mask {
            left: image.left(),
            top: image.top(),
            width: image.width() as i32,
            height: image.height() as i32,
            coverage: image.pixels().to_vec(),
        }
    }
}
