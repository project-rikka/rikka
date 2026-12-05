use std::path::PathBuf;

pub(crate) const PE32: u16 = 0x10b;
pub(crate) const PE32_PLUS: u16 = 0x20b;
pub(crate) const MACHINE_X86: u16 = 0x14c;
pub(crate) const MACHINE_X86_64: u16 = 0x8664;
pub(crate) const MACHINE_ARM64: u16 = 0xaa64;
pub(crate) const GUI: u16 = 2;
pub(crate) const CONSOLE: u16 = 3;
pub(crate) const EXECUTABLE: u16 = 0x0002;
pub(crate) const DLL: u16 = 0x2000;

const FILE_ALIGNMENT: usize = 0x200;
const SECTION_ALIGNMENT: usize = 0x1000;
const HEADERS_END: usize = 0x200;
const LFANEW: usize = 0x80;
const HIGH_BIT: u32 = 0x8000_0000;
const DATA_SECTION: u32 = 0x4000_0040;

pub(crate) fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from("apps/system/windows/crates/windows-pe/tests/data").join(name);
    std::fs::read(&path)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", path.display()))
}

#[derive(Clone)]
pub(crate) enum Key {
    Id(u32),
    Name(&'static str),
}

#[derive(Clone)]
pub(crate) struct Resource {
    pub(crate) kind: Key,
    pub(crate) name: Key,
    pub(crate) language: u16,
    pub(crate) data: Vec<u8>,
}

impl Resource {
    pub(crate) fn new(kind: u32, name: u32, language: u16, data: Vec<u8>) -> Resource {
        Resource {
            kind: Key::Id(kind),
            name: Key::Id(name),
            language,
            data,
        }
    }
}

#[derive(Clone)]
pub(crate) struct Builder {
    pub(crate) magic: u16,
    pub(crate) machine: u16,
    pub(crate) subsystem: u16,
    pub(crate) characteristics: u16,
    pub(crate) sections: Vec<(&'static str, Vec<u8>)>,
    pub(crate) resources: Vec<Resource>,
    pub(crate) clr: bool,
    pub(crate) overlay: Vec<u8>,
    pub(crate) certificate: Vec<u8>,
}

impl Builder {
    pub(crate) fn new() -> Builder {
        Builder {
            magic: PE32_PLUS,
            machine: MACHINE_X86_64,
            subsystem: GUI,
            characteristics: EXECUTABLE,
            sections: vec![(".text", vec![0xc3; 16])],
            resources: Vec::new(),
            clr: false,
            overlay: Vec::new(),
            certificate: Vec::new(),
        }
    }

    pub(crate) fn build(&self) -> Vec<u8> {
        let mut sections = self.sections.clone();
        let resource_rva = SECTION_ALIGNMENT
            * (1 + sections
                .iter()
                .map(|(_, data)| data.len().div_ceil(SECTION_ALIGNMENT).max(1))
                .sum::<usize>());
        let resource_directory = (!self.resources.is_empty()).then(|| {
            let data = resource_tree(&self.resources, resource_rva as u32);
            let size = data.len();
            sections.push((".rsrc", data));
            size
        });
        let directories_at = match self.magic {
            PE32 => 96,
            _ => 112,
        };
        let optional_size = directories_at + 16 * 8;
        let mut out = vec![0u8; LFANEW];
        out[..2].copy_from_slice(b"MZ");
        out[0x3c..0x40].copy_from_slice(&(LFANEW as u32).to_le_bytes());
        out.extend_from_slice(b"PE\0\0");
        out.extend_from_slice(&self.machine.to_le_bytes());
        out.extend_from_slice(&(sections.len() as u16).to_le_bytes());
        out.extend_from_slice(&[0; 12]);
        out.extend_from_slice(&(optional_size as u16).to_le_bytes());
        out.extend_from_slice(&self.characteristics.to_le_bytes());
        let optional_at = out.len();
        out.resize(optional_at + optional_size, 0);
        let put16 = |out: &mut Vec<u8>, at: usize, value: u16| {
            out[optional_at + at..optional_at + at + 2].copy_from_slice(&value.to_le_bytes());
        };
        let put32 = |out: &mut Vec<u8>, at: usize, value: u32| {
            out[optional_at + at..optional_at + at + 4].copy_from_slice(&value.to_le_bytes());
        };
        put16(&mut out, 0, self.magic);
        put32(&mut out, 32, SECTION_ALIGNMENT as u32);
        put32(&mut out, 36, FILE_ALIGNMENT as u32);
        put32(&mut out, 60, HEADERS_END as u32);
        put16(&mut out, 68, self.subsystem);
        put32(&mut out, directories_at - 4, 16);
        let mut raw = HEADERS_END;
        let mut address = SECTION_ALIGNMENT;
        let mut bodies = Vec::new();
        for (name, data) in &sections {
            let mut header = [0u8; 40];
            header[..name.len()].copy_from_slice(name.as_bytes());
            let raw_size = data.len().div_ceil(FILE_ALIGNMENT) * FILE_ALIGNMENT;
            header[8..12].copy_from_slice(&(data.len() as u32).to_le_bytes());
            header[12..16].copy_from_slice(&(address as u32).to_le_bytes());
            header[16..20].copy_from_slice(&(raw_size as u32).to_le_bytes());
            header[20..24].copy_from_slice(&(raw as u32).to_le_bytes());
            header[36..40].copy_from_slice(&DATA_SECTION.to_le_bytes());
            out.extend_from_slice(&header);
            let mut body = data.clone();
            body.resize(raw_size, 0);
            bodies.push(body);
            raw += raw_size;
            address += data.len().div_ceil(SECTION_ALIGNMENT).max(1) * SECTION_ALIGNMENT;
        }
        assert!(out.len() <= HEADERS_END);
        out.resize(HEADERS_END, 0);
        for body in bodies {
            out.extend_from_slice(&body);
        }
        if let Some(size) = resource_directory {
            put32(&mut out, directories_at + 16, resource_rva as u32);
            put32(&mut out, directories_at + 20, size as u32);
        }
        if self.clr {
            put32(&mut out, directories_at + 14 * 8, SECTION_ALIGNMENT as u32);
            put32(&mut out, directories_at + 14 * 8 + 4, 0x48);
        }
        out.extend_from_slice(&self.overlay);
        if !self.certificate.is_empty() {
            let at = out.len() as u32;
            put32(&mut out, directories_at + 4 * 8, at);
            put32(
                &mut out,
                directories_at + 4 * 8 + 4,
                self.certificate.len() as u32,
            );
            out.extend_from_slice(&self.certificate);
        }
        out
    }
}

fn patch(out: &mut [u8], at: usize, value: u32) {
    out[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn directory(out: &mut Vec<u8>, keys: &[Key]) -> usize {
    let at = out.len();
    let named = keys
        .iter()
        .filter(|key| matches!(key, Key::Name(_)))
        .count();
    out.extend_from_slice(&[0; 12]);
    out.extend_from_slice(&(named as u16).to_le_bytes());
    out.extend_from_slice(&((keys.len() - named) as u16).to_le_bytes());
    out.resize(out.len() + keys.len() * 8, 0);
    at
}

fn set_key(out: &mut [u8], slot: usize, key: &Key, strings_at: &mut Vec<(usize, &'static str)>) {
    match key {
        Key::Id(id) => patch(out, slot, *id),
        Key::Name(name) => strings_at.push((slot, name)),
    }
}

fn ordered<T: Clone>(items: &[(Key, T)]) -> Vec<(Key, T)> {
    let mut sorted = items.to_vec();
    sorted.sort_by_key(|(key, _)| matches!(key, Key::Id(_)));
    sorted
}

fn same(left: &Key, right: &Key) -> bool {
    match (left, right) {
        (Key::Id(left), Key::Id(right)) => left == right,
        (Key::Name(left), Key::Name(right)) => left == right,
        _ => false,
    }
}

type Languages = Vec<(Key, Vec<(u16, Vec<u8>)>)>;

fn grouped(resources: &[Resource]) -> Vec<(Key, Languages)> {
    let mut kinds: Vec<(Key, Languages)> = Vec::new();
    for resource in resources {
        let index = kinds.iter().position(|(key, _)| same(key, &resource.kind));
        let names = match index {
            Some(index) => &mut kinds[index].1,
            None => {
                kinds.push((resource.kind.clone(), Vec::new()));
                &mut kinds.last_mut().unwrap().1
            }
        };
        let index = names.iter().position(|(key, _)| same(key, &resource.name));
        let languages = match index {
            Some(index) => &mut names[index].1,
            None => {
                names.push((resource.name.clone(), Vec::new()));
                &mut names.last_mut().unwrap().1
            }
        };
        languages.push((resource.language, resource.data.clone()));
    }
    kinds
}

pub(crate) fn resource_tree(resources: &[Resource], rva: u32) -> Vec<u8> {
    let kinds = ordered(&grouped(resources));
    let mut out = Vec::new();
    let mut names_to_write = Vec::new();
    let mut leaves = Vec::new();
    let kind_keys: Vec<Key> = kinds.iter().map(|(key, _)| key.clone()).collect();
    directory(&mut out, &kind_keys);
    for (kind_index, (kind, names)) in kinds.iter().enumerate() {
        let slot = 16 + kind_index * 8;
        set_key(&mut out, slot, kind, &mut names_to_write);
        let names = ordered(names);
        let name_keys: Vec<Key> = names.iter().map(|(key, _)| key.clone()).collect();
        let name_directory = directory(&mut out, &name_keys);
        patch(&mut out, slot + 4, name_directory as u32 | HIGH_BIT);
        for (name_index, (name, languages)) in names.iter().enumerate() {
            let slot = name_directory + 16 + name_index * 8;
            set_key(&mut out, slot, name, &mut names_to_write);
            let language_keys: Vec<Key> = languages
                .iter()
                .map(|(language, _)| Key::Id(u32::from(*language)))
                .collect();
            let language_directory = directory(&mut out, &language_keys);
            patch(&mut out, slot + 4, language_directory as u32 | HIGH_BIT);
            for (index, (language, data)) in languages.iter().enumerate() {
                let slot = language_directory + 16 + index * 8;
                patch(&mut out, slot, u32::from(*language));
                let entry = out.len();
                out.extend_from_slice(&[0; 16]);
                patch(&mut out, slot + 4, entry as u32);
                leaves.push((entry, data.clone()));
            }
        }
    }
    for (slot, name) in names_to_write {
        let at = out.len();
        out.extend_from_slice(&(name.encode_utf16().count() as u16).to_le_bytes());
        for unit in name.encode_utf16() {
            out.extend_from_slice(&unit.to_le_bytes());
        }
        patch(&mut out, slot, at as u32 | HIGH_BIT);
    }
    for (entry, data) in leaves {
        out.resize(out.len().next_multiple_of(4), 0);
        let data_rva = rva + out.len() as u32;
        patch(&mut out, entry, data_rva);
        patch(&mut out, entry + 4, data.len() as u32);
        out.extend_from_slice(&data);
    }
    out
}

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}

fn block(key: &str, kind: u16, value: &[u8], value_length: u16, children: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&[0, 0]);
    out.extend_from_slice(&value_length.to_le_bytes());
    out.extend_from_slice(&kind.to_le_bytes());
    out.extend_from_slice(&wide(key));
    out.resize(out.len().next_multiple_of(4), 0);
    out.extend_from_slice(value);
    for child in children {
        out.resize(out.len().next_multiple_of(4), 0);
        out.extend_from_slice(child);
    }
    let length = out.len() as u16;
    out[..2].copy_from_slice(&length.to_le_bytes());
    out
}

pub(crate) struct VersionTable {
    pub(crate) language: u16,
    pub(crate) code_page: u16,
    pub(crate) strings: Vec<(&'static str, &'static str)>,
}

pub(crate) fn version_resource(file: [u16; 4], tables: &[VersionTable]) -> Vec<u8> {
    let mut fixed = Vec::new();
    fixed.extend_from_slice(&0xfeef_04bdu32.to_le_bytes());
    fixed.extend_from_slice(&0x0001_0000u32.to_le_bytes());
    fixed.extend_from_slice(&((u32::from(file[0]) << 16) | u32::from(file[1])).to_le_bytes());
    fixed.extend_from_slice(&((u32::from(file[2]) << 16) | u32::from(file[3])).to_le_bytes());
    fixed.extend_from_slice(&((u32::from(file[0]) << 16) | u32::from(file[1])).to_le_bytes());
    fixed.extend_from_slice(&((u32::from(file[2]) << 16) | u32::from(file[3])).to_le_bytes());
    fixed.resize(52, 0);
    let tables: Vec<Vec<u8>> = tables
        .iter()
        .map(|table| {
            let strings: Vec<Vec<u8>> = table
                .strings
                .iter()
                .map(|(key, value)| {
                    block(
                        key,
                        1,
                        &wide(value),
                        value.encode_utf16().count() as u16 + 1,
                        &[],
                    )
                })
                .collect();
            block(
                &format!("{:04X}{:04X}", table.language, table.code_page),
                1,
                &[],
                0,
                &strings,
            )
        })
        .collect();
    let string_file_info = block("StringFileInfo", 1, &[], 0, &tables);
    block("VS_VERSION_INFO", 0, &fixed, 52, &[string_file_info])
}

pub(crate) fn dib_icon(
    width: u32,
    height: u32,
    depth: u16,
    mask_bit: impl Fn(u32, u32) -> bool,
    color: impl Fn(u32, u32) -> [u8; 4],
) -> Vec<u8> {
    let colors = match depth {
        1 | 4 | 8 => 1u32 << depth,
        _ => 0,
    };
    let mut out = Vec::new();
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(width as i32).to_le_bytes());
    out.extend_from_slice(&((height * 2) as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&depth.to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&[0; 8]);
    out.extend_from_slice(&colors.to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    for index in 0..colors {
        let level = (index * 255 / (colors - 1)) as u8;
        out.extend_from_slice(&[level, 0, 255 - level, 0]);
    }
    let stride = (width as usize * usize::from(depth)).div_ceil(32) * 4;
    for y in (0..height).rev() {
        let mut row = vec![0u8; stride];
        for x in 0..width {
            let [b, g, r, a] = color(x, y);
            let x = x as usize;
            match depth {
                32 => row[x * 4..x * 4 + 4].copy_from_slice(&[b, g, r, a]),
                24 => row[x * 3..x * 3 + 3].copy_from_slice(&[b, g, r]),
                8 => row[x] = b,
                4 => row[x / 2] |= (b & 0x0f) << (4 * (1 - x % 2)),
                _ => row[x / 8] |= (b & 1) << (7 - x % 8),
            }
        }
        out.extend_from_slice(&row);
    }
    let mask_stride = (width as usize).div_ceil(32) * 4;
    for y in (0..height).rev() {
        let mut row = vec![0u8; mask_stride];
        for x in 0..width {
            if mask_bit(x, y) {
                row[x as usize / 8] |= 0x80 >> (x % 8);
            }
        }
        out.extend_from_slice(&row);
    }
    out
}

pub(crate) struct Entry {
    pub(crate) width: u8,
    pub(crate) height: u8,
    pub(crate) depth: u16,
    pub(crate) id: u16,
}

pub(crate) fn group_icon(entries: &[Entry]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&[0, 0, 1, 0]);
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    for entry in entries {
        out.extend_from_slice(&[entry.width, entry.height, 0, 0]);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&entry.depth.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&entry.id.to_le_bytes());
    }
    out
}

pub(crate) fn png_icon(size: u32, color: [u8; 4]) -> Vec<u8> {
    let pixels = color.repeat((size * size) as usize);
    rikka_image::Image::from_rgba8(size, size, pixels)
        .and_then(|image| image.encode(rikka_image::Png))
        .expect("png encodes")
}
