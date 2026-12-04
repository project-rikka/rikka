use std::path::PathBuf;

use rikka_file_format::{BinaryFormat, DecodeError, Reader, Writer};
use rikka_text_font::Tag;

use crate::config::Alias;
use crate::coverage::{PAGE_COUNT, Page};
use crate::discovery::{FileStamp, Witness};
use crate::face::{Axis, AxisRange, ColorFormats, FaceRecord, Slope};
use crate::index::snapshot::{Listed, Snapshot};
use crate::index::{checksum, path};

const FORMAT: BinaryFormat = BinaryFormat::new("font index", *b"RKFONTIX");
const PAGE_BYTES: usize = 32;
const FILE_BYTES: usize = 40;
const FACE_BYTES: usize = 50;
const AXIS_BYTES: usize = 17;
const COVERAGE_BYTES: usize = 6;
const SNAPSHOT_BYTES: usize = 21;
const WITNESS_BYTES: usize = 5;
const ALIAS_BYTES: usize = 16;
const LISTED_BYTES: usize = 5;
const NAME_BYTES: usize = 4;

const UPRIGHT: u8 = 1;
const ITALIC: u8 = 2;
const OBLIQUE: u8 = 4;
const COLR: u8 = 1;
const CBDT: u8 = 2;
const SBIX: u8 = 4;
const SVG: u8 = 8;

#[derive(Debug, Default)]
pub(crate) struct IndexContents {
    pub(crate) pages: Vec<Page>,
    pub(crate) files: Vec<IndexedFile>,
    pub(crate) snapshots: Vec<Snapshot>,
}

#[derive(Debug)]
pub(crate) struct IndexedFile {
    pub(crate) path: PathBuf,
    pub(crate) stamp: FileStamp,
    pub(crate) faces: Vec<FaceRecord>,
}

pub(crate) fn encode(contents: &IndexContents) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut writer = Writer::new(&mut bytes);
    FORMAT.write_header(&mut writer);
    writer.count32(contents.pages.len());
    for page in &contents.pages {
        writer.put_all(page);
    }
    let files: Vec<(&[u8], &IndexedFile)> = contents
        .files
        .iter()
        .filter_map(|file| Some((path::encode(&file.path)?, file)))
        .collect();
    writer.count32(files.len());
    for (path, file) in files {
        writer.bytes(path);
        encode_stamp(&mut writer, &file.stamp);
        writer.count32(file.faces.len());
        for face in &file.faces {
            encode_face(&mut writer, face);
        }
    }
    let snapshots: Vec<&Snapshot> = contents
        .snapshots
        .iter()
        .filter(|snapshot| encodable(snapshot))
        .collect();
    writer.count32(snapshots.len());
    for snapshot in snapshots {
        encode_snapshot(&mut writer, snapshot);
    }
    checksum::seal(bytes)
}

fn encode_stamp(writer: &mut Writer<'_>, stamp: &FileStamp) {
    writer.put(&stamp.size);
    writer.put(&stamp.modified);
    writer.put(&stamp.modified_nanos);
    writer.put(&stamp.inode);
    writer.put(&stamp.device);
}

fn encodable(snapshot: &Snapshot) -> bool {
    snapshot.cwd.iter().all(|cwd| path::encode(cwd).is_some())
        && snapshot
            .witnesses
            .iter()
            .all(|witness| path::encode(&witness.path).is_some())
        && snapshot
            .files
            .iter()
            .all(|listed| path::encode(&listed.path).is_some())
}

fn encoded(path: &std::path::Path) -> &[u8] {
    path::encode(path).unwrap_or_default()
}

fn encode_snapshot(writer: &mut Writer<'_>, snapshot: &Snapshot) {
    writer.bytes(&snapshot.key);
    writer.put(&snapshot.cwd.is_some());
    writer.bytes(snapshot.cwd.as_deref().map_or(&[][..], encoded));
    writer.count32(snapshot.witnesses.len());
    for witness in &snapshot.witnesses {
        writer.bytes(encoded(&witness.path));
        writer.put(&witness.stamp.is_some());
        if let Some(stamp) = &witness.stamp {
            encode_stamp(writer, stamp);
        }
    }
    writer.count32(snapshot.aliases.len());
    for (family, alias) in &snapshot.aliases {
        writer.str(family);
        for names in [&alias.prefer, &alias.accept, &alias.default] {
            writer.count32(names.len());
            for name in names {
                writer.str(name);
            }
        }
    }
    writer.count32(snapshot.files.len());
    for listed in &snapshot.files {
        writer.bytes(encoded(&listed.path));
        writer.put(&listed.sealed);
    }
}

fn encode_face(writer: &mut Writer<'_>, face: &FaceRecord) {
    writer.put(&face.index);
    writer.count32(face.families.len());
    for family in &face.families {
        writer.str(family);
    }
    writer.str(&face.style_name);
    writer.str(&face.full_name);
    for range in [face.weight, face.width] {
        writer.put_all(&[range.min, range.default, range.max]);
    }
    let slope = face.slope;
    let (low, high) = slope.oblique.unwrap_or_default();
    writer.tag(pack(&[
        (slope.upright, UPRIGHT),
        (slope.italic, ITALIC),
        (slope.oblique.is_some(), OBLIQUE),
    ]));
    writer.put_all(&[low, high]);
    writer.put(&face.monospace);
    let color = face.color;
    writer.tag(pack(&[
        (color.colr, COLR),
        (color.cbdt, CBDT),
        (color.sbix, SBIX),
        (color.svg, SVG),
    ]));
    writer.count32(face.axes.len());
    for axis in &face.axes {
        writer.put(&axis.tag.to_u32());
        writer.put_all(&[axis.min, axis.default, axis.max]);
        writer.put(&axis.hidden);
    }
    writer.count32(face.scripts.len());
    for script in &face.scripts {
        writer.put(&script.to_u32());
    }
    writer.count32(face.coverage.len());
    for &(page, slot) in &face.coverage {
        writer.put(&page);
        writer.put(&slot);
    }
}

fn pack(flags: &[(bool, u8)]) -> u8 {
    flags
        .iter()
        .filter(|(set, _)| *set)
        .fold(0, |packed, (_, bit)| packed | bit)
}

pub(crate) fn decode(bytes: &[u8]) -> Option<IndexContents> {
    let body = checksum::open(bytes)?;
    decode_contents(&mut Reader::new(body)).ok()
}

fn decode_contents(reader: &mut Reader<'_>) -> Result<IndexContents, DecodeError> {
    FORMAT.read_header(reader)?;
    let page_count = reader.count32(PAGE_BYTES)?;
    let pages = (0..page_count)
        .map(|_| {
            let bytes = reader.array::<PAGE_BYTES>()?;
            let (words, _) = bytes.as_chunks::<8>();
            Ok(std::array::from_fn(|index| {
                u64::from_le_bytes(words[index])
            }))
        })
        .collect::<Result<Vec<Page>, DecodeError>>()?;
    let file_count = reader.count32(FILE_BYTES)?;
    let mut files = Vec::with_capacity(file_count);
    for _ in 0..file_count {
        let path = path::decode(reader.bytes()?)?;
        let stamp = decode_stamp(reader)?;
        let face_count = reader.count32(FACE_BYTES)?;
        let faces = (0..face_count)
            .map(|_| decode_face(reader, pages.len()))
            .collect::<Result<Vec<_>, _>>()?;
        files.push(IndexedFile { path, stamp, faces });
    }
    let snapshot_count = reader.count32(SNAPSHOT_BYTES)?;
    let snapshots = (0..snapshot_count)
        .map(|_| decode_snapshot(reader))
        .collect::<Result<Vec<_>, _>>()?;
    reader.finish()?;
    Ok(IndexContents {
        pages,
        files,
        snapshots,
    })
}

fn decode_stamp(reader: &mut Reader<'_>) -> Result<FileStamp, DecodeError> {
    Ok(FileStamp {
        size: reader.get()?,
        modified: reader.get()?,
        modified_nanos: reader.get()?,
        inode: reader.get()?,
        device: reader.get()?,
    })
}

fn decode_snapshot(reader: &mut Reader<'_>) -> Result<Snapshot, DecodeError> {
    let key = reader.bytes()?.to_vec();
    let has_cwd: bool = reader.get()?;
    let cwd = path::decode(reader.bytes()?)?;
    let witness_count = reader.count32(WITNESS_BYTES)?;
    let witnesses = (0..witness_count)
        .map(|_| {
            let path = path::decode(reader.bytes()?)?;
            let present: bool = reader.get()?;
            let stamp = match present {
                true => Some(decode_stamp(reader)?),
                false => None,
            };
            Ok(Witness { path, stamp })
        })
        .collect::<Result<Vec<_>, DecodeError>>()?;
    let alias_count = reader.count32(ALIAS_BYTES)?;
    let aliases = (0..alias_count)
        .map(|_| {
            let family = reader.str()?.to_owned();
            let mut names = || {
                let count = reader.count32(NAME_BYTES)?;
                (0..count)
                    .map(|_| reader.str().map(str::to_owned))
                    .collect::<Result<Vec<_>, _>>()
            };
            let alias = Alias {
                prefer: names()?,
                accept: names()?,
                default: names()?,
            };
            Ok((family, alias))
        })
        .collect::<Result<Vec<_>, DecodeError>>()?;
    let listed_count = reader.count32(LISTED_BYTES)?;
    let files = (0..listed_count)
        .map(|_| {
            Ok(Listed {
                path: path::decode(reader.bytes()?)?,
                sealed: reader.get()?,
            })
        })
        .collect::<Result<Vec<_>, DecodeError>>()?;
    Ok(Snapshot {
        key,
        cwd: has_cwd.then_some(cwd),
        witnesses,
        aliases,
        files,
    })
}

fn decode_face(reader: &mut Reader<'_>, page_count: usize) -> Result<FaceRecord, DecodeError> {
    let index = reader.get()?;
    let family_count = reader.count32(4)?;
    if family_count == 0 {
        return Err(DecodeError::Malformed("face has no family"));
    }
    let families = (0..family_count)
        .map(|_| reader.str().map(Box::from))
        .collect::<Result<Vec<Box<str>>, _>>()?;
    let style_name = reader.str()?.into();
    let full_name = reader.str()?.into();
    let weight = range(reader)?;
    let width = range(reader)?;
    let slope_flags = reader.tag()?;
    let oblique = (finite(reader)?, finite(reader)?);
    let slope = Slope {
        upright: slope_flags & UPRIGHT != 0,
        italic: slope_flags & ITALIC != 0,
        oblique: (slope_flags & OBLIQUE != 0).then_some(oblique),
    };
    let monospace = reader.get()?;
    let color_flags = reader.tag()?;
    let color = ColorFormats {
        colr: color_flags & COLR != 0,
        cbdt: color_flags & CBDT != 0,
        sbix: color_flags & SBIX != 0,
        svg: color_flags & SVG != 0,
    };
    let axis_count = reader.count32(AXIS_BYTES)?;
    let axes = (0..axis_count)
        .map(|_| {
            Ok(Axis {
                tag: Tag::from_u32(reader.get()?),
                min: finite(reader)?,
                default: finite(reader)?,
                max: finite(reader)?,
                hidden: reader.get()?,
            })
        })
        .collect::<Result<Vec<_>, DecodeError>>()?;
    let script_count = reader.count32(4)?;
    let scripts = (0..script_count)
        .map(|_| reader.get().map(Tag::from_u32))
        .collect::<Result<Vec<_>, _>>()?;
    let coverage_count = reader.count32(COVERAGE_BYTES)?;
    let mut coverage = Vec::with_capacity(coverage_count);
    for _ in 0..coverage_count {
        let page: u16 = reader.get()?;
        let slot: u32 = reader.get()?;
        let ascending = coverage.last().is_none_or(|&(previous, _)| previous < page);
        if usize::from(page) >= PAGE_COUNT || slot as usize >= page_count || !ascending {
            return Err(DecodeError::Malformed(
                "coverage entry out of order or range",
            ));
        }
        coverage.push((page, slot));
    }
    Ok(FaceRecord {
        index,
        families,
        style_name,
        full_name,
        weight,
        width,
        slope,
        monospace,
        color,
        axes,
        scripts,
        coverage,
    })
}

fn range(reader: &mut Reader<'_>) -> Result<AxisRange, DecodeError> {
    Ok(AxisRange {
        min: finite(reader)?,
        default: finite(reader)?,
        max: finite(reader)?,
    })
}

fn finite(reader: &mut Reader<'_>) -> Result<f32, DecodeError> {
    let value: f32 = reader.get()?;
    match value.is_finite() {
        true => Ok(value),
        false => Err(DecodeError::Malformed("value is not finite")),
    }
}
