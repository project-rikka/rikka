use std::io::{Read, Write};
use std::ops::Range;
use std::sync::Arc;

use crate::error::{Error, Result};
use crate::geometry::Rect;
use crate::io::{Reader, Writer};
use crate::pixels::{Depth, Plane};

const MAX_DEFLATE_RATIO: usize = 1032;
const MAX_PACK_BITS_RATIO: usize = 64;
const UNQUESTIONED_BYTES: usize = 64 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Compression {
    Raw,
    #[default]
    Rle,
    Zip,
    ZipPredicted,
}

impl Compression {
    pub fn from_code(code: u16) -> Option<Self> {
        match code {
            0 => Some(Compression::Raw),
            1 => Some(Compression::Rle),
            2 => Some(Compression::Zip),
            3 => Some(Compression::ZipPredicted),
            _ => None,
        }
    }

    pub fn code(self) -> u16 {
        match self {
            Compression::Raw => 0,
            Compression::Rle => 1,
            Compression::Zip => 2,
            Compression::ZipPredicted => 3,
        }
    }
}

#[derive(Clone, PartialEq)]
pub enum Encoded {
    Raw(Arc<[u8]>),
    Rle { rows: Arc<[u32]>, packed: Arc<[u8]> },
    Zip(Arc<[u8]>),
    ZipPredicted(Arc<[u8]>),
}

impl std::fmt::Debug for Encoded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Encoded::{:?}({} bytes)",
            self.compression(),
            self.payload_len()
        )
    }
}

impl Default for Encoded {
    fn default() -> Self {
        Encoded::Raw(Arc::default())
    }
}

#[derive(Debug)]
pub struct ChannelRows<'a> {
    width: u32,
    height: u32,
    depth: Depth,
    source: RowSource<'a>,
}

#[derive(Debug)]
enum RowSource<'a> {
    Raw(&'a [u8]),
    Rle {
        packed: &'a [u8],
        starts: Vec<usize>,
    },
    Decoded(Plane),
}

impl ChannelRows<'_> {
    pub fn normalized_into(&self, rows: Range<u32>, out: &mut [f32]) {
        let end = rows.end.min(self.height);
        let rows = rows.start.min(end)..end;
        let (packed, starts) = match &self.source {
            RowSource::Decoded(plane) => return plane.normalized_rows_into(rows, out),
            RowSource::Raw(data) => (*data, None),
            RowSource::Rle { packed, starts } => (*packed, Some(starts)),
        };
        let width = self.width as usize;
        let row_bytes = self.depth.row_bytes(self.width);
        let mut line = Vec::with_capacity(row_bytes);
        for (index, y) in rows.map(|y| y as usize).enumerate() {
            line.clear();
            match starts {
                None => {
                    let start = (y * row_bytes).min(packed.len());
                    let end = ((y + 1) * row_bytes).min(packed.len());
                    line.extend_from_slice(&packed[start..end]);
                }
                Some(starts) if y + 1 < starts.len() => {
                    unpack_bits(&packed[starts[y]..starts[y + 1]], &mut line, row_bytes);
                }
                Some(_) => {}
            }
            line.resize(row_bytes, 0);
            normalize_row(
                self.depth,
                &line,
                &mut out[index * width..(index + 1) * width],
            );
        }
    }
}

fn normalize_row(depth: Depth, bytes: &[u8], out: &mut [f32]) {
    match depth {
        Depth::Eight => {
            for (slot, &value) in out.iter_mut().zip(bytes) {
                *slot = f32::from(value) / 255.0;
            }
        }
        Depth::Sixteen => {
            for (slot, pair) in out.iter_mut().zip(bytes.as_chunks::<2>().0) {
                *slot = f32::from(u16::from_be_bytes(*pair)) / 65535.0;
            }
        }
        Depth::ThirtyTwo => {
            for (slot, quad) in out.iter_mut().zip(bytes.as_chunks::<4>().0) {
                *slot = f32::from_be_bytes(*quad);
            }
        }
        Depth::One => unreachable!("1-bit channels are read whole"),
    }
}

impl Encoded {
    pub fn rows(&self, width: u32, height: u32, depth: Depth) -> Result<ChannelRows<'_>> {
        let expected =
            usize::try_from(depth.plane_bytes(width, height)).map_err(|_| Error::Oversized)?;
        let row_bytes = depth.row_bytes(width);
        if self.max_decoded_len().saturating_add(row_bytes) < expected {
            return Err(Error::CorruptChannel);
        }
        let source = match (self, depth) {
            (_, Depth::One) | (Encoded::Zip(_) | Encoded::ZipPredicted(_), _) => {
                RowSource::Decoded(self.decode(width, height, depth)?)
            }
            (Encoded::Raw(data), _) => RowSource::Raw(data),
            (Encoded::Rle { rows, packed }, _) => {
                let kept = rows.len().min(height as usize);
                if (kept + 1) * row_bytes < expected {
                    return Err(Error::CorruptChannel);
                }
                let mut starts = Vec::with_capacity(kept + 1);
                starts.push(0);
                let mut offset = 0;
                for &count in &rows[..kept] {
                    offset = (offset + count as usize).min(packed.len());
                    starts.push(offset);
                }
                RowSource::Rle { packed, starts }
            }
        };
        Ok(ChannelRows {
            width,
            height,
            depth,
            source,
        })
    }

    pub fn compression(&self) -> Compression {
        match self {
            Encoded::Raw(_) => Compression::Raw,
            Encoded::Rle { .. } => Compression::Rle,
            Encoded::Zip(_) => Compression::Zip,
            Encoded::ZipPredicted(_) => Compression::ZipPredicted,
        }
    }

    fn payload_len(&self) -> usize {
        self.payload().len()
    }

    pub fn payload(&self) -> &Arc<[u8]> {
        match self {
            Encoded::Raw(data) | Encoded::Zip(data) | Encoded::ZipPredicted(data) => data,
            Encoded::Rle { packed, .. } => packed,
        }
    }

    pub fn held_bytes(&self) -> usize {
        let rows = match self {
            Encoded::Rle { rows, .. } => size_of_val::<[u32]>(rows),
            _ => 0,
        };
        rows + self.payload_len()
    }

    pub fn encode(plane: &Plane, compression: Compression) -> Encoded {
        let width = plane.width();
        let height = plane.height();
        let depth = plane.depth();
        let raw = plane.to_bytes();
        match compression {
            Compression::Raw => Encoded::Raw(raw.into()),
            Compression::Rle => {
                let row_bytes = depth.row_bytes(width);
                let mut rows = Vec::with_capacity(height as usize);
                let mut packed = Vec::with_capacity(raw.len() / 2);
                if row_bytes > 0 {
                    for row in raw.chunks_exact(row_bytes) {
                        let before = packed.len();
                        pack_bits(row, &mut packed);
                        rows.push((packed.len() - before) as u32);
                    }
                }
                Encoded::Rle {
                    rows: rows.into(),
                    packed: packed.into(),
                }
            }
            Compression::Zip => Encoded::Zip(deflate(&raw).into()),
            Compression::ZipPredicted => {
                let mut data = raw;
                predict(&mut data, width, depth);
                Encoded::ZipPredicted(deflate(&data).into())
            }
        }
    }

    /// The channel with `patch` written over `area` (in channel pixels), in the same compression.
    ///
    /// Raw and RLE channels keep the stored bytes of every row outside `area` and re-pack only the
    /// rows it crosses, so the result equals encoding the patched plane whole.
    pub fn patched(
        &self,
        width: u32,
        height: u32,
        depth: Depth,
        area: Rect,
        patch: &Plane,
    ) -> Result<Encoded> {
        let fits = Rect::from_size(0, 0, width, height).encloses(&area)
            && patch.width() == area.width()
            && patch.height() == area.height()
            && patch.depth() == depth;
        if !fits {
            return Err(Error::Planes("the patch does not fit the channel"));
        }
        let row_bytes = depth.row_bytes(width);
        let expected =
            usize::try_from(depth.plane_bytes(width, height)).map_err(|_| Error::Oversized)?;
        let patch_bytes = patch.to_bytes();
        let splice = Splice {
            start: depth.row_bytes(area.left as u32),
            row_bytes: depth.row_bytes(area.width()),
            bytes: &patch_bytes,
            top: area.top as usize,
        };
        let rows = area.top as usize..area.bottom as usize;
        match (self, depth) {
            (_, Depth::One) => self.patched_values(width, height, depth, area, patch),
            (Encoded::Raw(data), _) if data.len() >= expected => {
                let mut data = data.to_vec();
                for y in rows {
                    splice.write(y, &mut data[y * row_bytes..(y + 1) * row_bytes]);
                }
                Ok(Encoded::Raw(data.into()))
            }
            (
                Encoded::Rle {
                    rows: counts,
                    packed,
                },
                _,
            ) if counts.len() >= height as usize => {
                let mut starts = Vec::with_capacity(counts.len() + 1);
                starts.push(0);
                let mut offset = 0usize;
                for &count in counts.iter() {
                    offset = (offset + count as usize).min(packed.len());
                    starts.push(offset);
                }
                let mut counts = counts.to_vec();
                let mut out = Vec::with_capacity(packed.len());
                out.extend_from_slice(&packed[..starts[rows.start]]);
                let mut line = Vec::with_capacity(row_bytes);
                for y in rows.clone() {
                    line.clear();
                    unpack_bits(&packed[starts[y]..starts[y + 1]], &mut line, row_bytes);
                    line.resize(row_bytes, 0);
                    splice.write(y, &mut line);
                    let before = out.len();
                    pack_bits(&line, &mut out);
                    counts[y] = (out.len() - before) as u32;
                }
                out.extend_from_slice(&packed[starts[rows.end]..]);
                Ok(Encoded::Rle {
                    rows: counts.into(),
                    packed: out.into(),
                })
            }
            _ => {
                let mut raw = self.decode_bytes(width, height, depth, expected)?;
                for y in rows {
                    splice.write(y, &mut raw[y * row_bytes..(y + 1) * row_bytes]);
                }
                let plane = Plane::from_stored(width, height, depth, raw.into())?;
                Ok(Encoded::encode(&plane, self.compression()))
            }
        }
    }

    fn patched_values(
        &self,
        width: u32,
        height: u32,
        depth: Depth,
        area: Rect,
        patch: &Plane,
    ) -> Result<Encoded> {
        let mut values = self.decode(width, height, depth)?.to_normalized();
        let patched = patch.to_normalized();
        let across = area.width() as usize;
        for (index, y) in (area.top as usize..area.bottom as usize).enumerate() {
            let start = y * width as usize + area.left as usize;
            values[start..start + across]
                .copy_from_slice(&patched[index * across..(index + 1) * across]);
        }
        let plane = Plane::from_normalized(width, height, depth, &values)?;
        Ok(Encoded::encode(&plane, self.compression()))
    }

    pub fn decode(&self, width: u32, height: u32, depth: Depth) -> Result<Plane> {
        let expected =
            usize::try_from(depth.plane_bytes(width, height)).map_err(|_| Error::Oversized)?;
        let raw = self.decode_bytes(width, height, depth, expected)?;
        Plane::from_stored(width, height, depth, raw.into())
    }

    pub(crate) fn decode_bytes(
        &self,
        width: u32,
        height: u32,
        depth: Depth,
        expected: usize,
    ) -> Result<Vec<u8>> {
        let row_bytes = depth.row_bytes(width);
        if self.max_decoded_len().saturating_add(row_bytes) < expected {
            return Err(Error::CorruptChannel);
        }
        let mut raw = match self {
            Encoded::Raw(data) => data.to_vec(),
            Encoded::Rle { rows, packed } => {
                let mut out = Vec::with_capacity(expected);
                let mut offset = 0usize;
                for &count in rows.iter().take(height as usize) {
                    let end = (offset + count as usize).min(packed.len());
                    let start = out.len();
                    unpack_bits(&packed[offset.min(end)..end], &mut out, row_bytes);
                    out.resize(start + row_bytes, 0);
                    offset = end;
                }
                out
            }
            Encoded::Zip(data) => inflate(data, expected)?,
            Encoded::ZipPredicted(data) => {
                let mut out = inflate(data, expected)?;
                out.resize(expected, 0);
                unpredict(&mut out, width, depth);
                out
            }
        };
        if raw.len() < expected
            && !matches!(self, Encoded::Raw(_))
            && raw.len() + row_bytes < expected
        {
            return Err(Error::CorruptChannel);
        }
        raw.resize(expected, 0);
        Ok(raw)
    }

    fn max_decoded_len(&self) -> usize {
        match self {
            Encoded::Raw(data) => data.len().max(UNQUESTIONED_BYTES),
            Encoded::Rle { packed, .. } => packed.len().saturating_mul(MAX_PACK_BITS_RATIO),
            Encoded::Zip(data) | Encoded::ZipPredicted(data) => {
                data.len().saturating_mul(MAX_DEFLATE_RATIO)
            }
        }
    }

    pub(crate) fn read_channel(
        reader: &mut Reader<'_>,
        compression: Compression,
        height: u32,
        wide: bool,
    ) -> Result<Encoded> {
        Ok(match compression {
            Compression::Raw => Encoded::Raw(reader.take_rest().into()),
            Compression::Rle => Encoded::Rle {
                rows: read_counts(reader, height, wide)?.into(),
                packed: reader.take_rest().into(),
            },
            Compression::Zip => Encoded::Zip(reader.take_rest().into()),
            Compression::ZipPredicted => Encoded::ZipPredicted(reader.take_rest().into()),
        })
    }

    pub(crate) fn write_body(&self, writer: &mut Writer, wide: bool) -> Result<()> {
        match self {
            Encoded::Raw(data) | Encoded::Zip(data) | Encoded::ZipPredicted(data) => {
                writer.bytes(data)
            }
            Encoded::Rle { rows, packed } => {
                write_counts(writer, rows, wide)?;
                writer.bytes(packed);
            }
        }
        Ok(())
    }

    pub(crate) fn file_len(&self, wide: bool) -> u64 {
        let counts = match self {
            Encoded::Rle { rows, .. } => rows.len() * if wide { 4 } else { 2 },
            _ => 0,
        };
        (2 + counts + self.payload_len()) as u64
    }

    pub(crate) fn read_composite(
        reader: &mut Reader<'_>,
        channels: usize,
        width: u32,
        height: u32,
        depth: Depth,
        wide: bool,
    ) -> Result<Vec<Encoded>> {
        let code = reader.u16()?;
        let compression = Compression::from_code(code).ok_or(Error::Invalid {
            what: "composite compression",
            value: i64::from(code),
        })?;
        let plane_bytes =
            usize::try_from(depth.plane_bytes(width, height)).map_err(|_| Error::Oversized)?;
        match compression {
            Compression::Raw => (0..channels)
                .map(|_| {
                    let take = plane_bytes.min(reader.remaining());
                    Ok(Encoded::Raw(reader.bytes(take)?.into()))
                })
                .collect(),
            Compression::Rle => {
                let mut counts = Vec::with_capacity(channels);
                for _ in 0..channels {
                    counts.push(read_counts(reader, height, wide)?);
                }
                counts
                    .into_iter()
                    .map(|rows| {
                        let total: u64 = rows.iter().map(|&r| u64::from(r)).sum();
                        let take = usize::try_from(total)
                            .map_err(|_| Error::Oversized)?
                            .min(reader.remaining());
                        Ok(Encoded::Rle {
                            rows: rows.into(),
                            packed: reader.bytes(take)?.into(),
                        })
                    })
                    .collect()
            }
            Compression::Zip | Compression::ZipPredicted => {
                let all = inflate(reader.take_rest(), plane_bytes * channels)?;
                Ok(all
                    .chunks(plane_bytes.max(1))
                    .take(channels)
                    .map(|chunk| {
                        let mut data = chunk.to_vec();
                        data.resize(plane_bytes, 0);
                        if compression == Compression::ZipPredicted {
                            unpredict(&mut data, width, depth);
                        }
                        Encoded::Raw(data.into())
                    })
                    .collect())
            }
        }
    }

    pub(crate) fn write_composite(
        writer: &mut Writer,
        planes: &[Encoded],
        wide: bool,
    ) -> Result<()> {
        let compression = planes
            .first()
            .map_or(Compression::Raw, Encoded::compression);
        writer.u16(compression.code());
        match compression {
            Compression::Rle => {
                for plane in planes {
                    if let Encoded::Rle { rows, .. } = plane {
                        write_counts(writer, rows, wide)?;
                    }
                }
                for plane in planes {
                    if let Encoded::Rle { packed, .. } = plane {
                        writer.bytes(packed);
                    }
                }
            }
            _ => {
                for plane in planes {
                    if let Encoded::Raw(data) = plane {
                        writer.bytes(data);
                    }
                }
            }
        }
        Ok(())
    }
}

fn read_counts(reader: &mut Reader<'_>, height: u32, wide: bool) -> Result<Vec<u32>> {
    let width = if wide { 4 } else { 2 };
    let mut rows = Vec::with_capacity((height as usize).min(reader.remaining() / width));
    for _ in 0..height {
        rows.push(if wide {
            reader.u32()?
        } else {
            u32::from(reader.u16()?)
        });
    }
    Ok(rows)
}

fn write_counts(writer: &mut Writer, rows: &[u32], wide: bool) -> Result<()> {
    for &count in rows {
        if wide {
            writer.u32(count);
        } else {
            writer.u16(u16::try_from(count).map_err(|_| Error::Oversized)?);
        }
    }
    Ok(())
}

struct Splice<'a> {
    start: usize,
    row_bytes: usize,
    bytes: &'a [u8],
    top: usize,
}

impl Splice<'_> {
    fn write(&self, y: usize, row: &mut [u8]) {
        let at = (y - self.top) * self.row_bytes;
        row[self.start..self.start + self.row_bytes]
            .copy_from_slice(&self.bytes[at..at + self.row_bytes]);
    }
}

pub(crate) fn pack_bits(row: &[u8], out: &mut Vec<u8>) {
    let mut index = 0;
    let length = row.len();
    while index < length {
        let mut run = 1;
        while index + run < length && run < 128 && row[index + run] == row[index] {
            run += 1;
        }
        if run >= 3 || (run == 2 && index + run == length) {
            out.push((257 - run) as u8);
            out.push(row[index]);
            index += run;
            continue;
        }
        let start = index;
        let mut literal = 0;
        while index < length && literal < 128 {
            if index + 2 < length && row[index] == row[index + 1] && row[index] == row[index + 2] {
                break;
            }
            index += 1;
            literal += 1;
        }
        out.push((literal - 1) as u8);
        out.extend_from_slice(&row[start..start + literal]);
    }
}

pub(crate) fn unpack_bits(packed: &[u8], out: &mut Vec<u8>, row_bytes: usize) {
    let limit = out.len() + row_bytes;
    let mut index = 0;
    while index < packed.len() && out.len() < limit {
        let header = packed[index] as i8;
        index += 1;
        if header >= 0 {
            let count = header as usize + 1;
            let end = (index + count).min(packed.len());
            let take = (end - index).min(limit - out.len());
            out.extend_from_slice(&packed[index..index + take]);
            index = end;
        } else if header != -128 {
            let count = (1 - i32::from(header)) as usize;
            let Some(&value) = packed.get(index) else {
                break;
            };
            index += 1;
            let take = count.min(limit - out.len());
            out.resize(out.len() + take, value);
        }
    }
}

pub(crate) fn deflate(data: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::ZlibEncoder::new(
        Vec::with_capacity(data.len() / 2),
        flate2::Compression::default(),
    );
    encoder.write_all(data).expect("in-memory write");
    encoder.finish().expect("in-memory write")
}

pub(crate) fn inflate(data: &[u8], limit: usize) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(limit.min(data.len().saturating_mul(MAX_DEFLATE_RATIO)));
    let decoder = flate2::read::ZlibDecoder::new(data);
    decoder
        .take(limit as u64 + 1)
        .read_to_end(&mut out)
        .map_err(|_| Error::CorruptChannel)?;
    if out.len() > limit {
        return Err(Error::CorruptChannel);
    }
    Ok(out)
}

fn predict(data: &mut [u8], width: u32, depth: Depth) {
    let width = width as usize;
    match depth {
        Depth::One | Depth::Eight => {
            for row in data.chunks_exact_mut(width.max(1)) {
                for x in (1..row.len()).rev() {
                    row[x] = row[x].wrapping_sub(row[x - 1]);
                }
            }
        }
        Depth::Sixteen => {
            for row in data.chunks_exact_mut((width * 2).max(1)) {
                for x in (1..width).rev() {
                    let current = u16::from_be_bytes([row[x * 2], row[x * 2 + 1]]);
                    let previous = u16::from_be_bytes([row[x * 2 - 2], row[x * 2 - 1]]);
                    row[x * 2..x * 2 + 2]
                        .copy_from_slice(&current.wrapping_sub(previous).to_be_bytes());
                }
            }
        }
        Depth::ThirtyTwo => {
            let mut planar = vec![0u8; width * 4];
            for row in data.chunks_exact_mut((width * 4).max(1)) {
                for x in 0..width {
                    for byte in 0..4 {
                        planar[byte * width + x] = row[x * 4 + byte];
                    }
                }
                for x in (1..planar.len()).rev() {
                    planar[x] = planar[x].wrapping_sub(planar[x - 1]);
                }
                row.copy_from_slice(&planar);
            }
        }
    }
}

fn unpredict(data: &mut [u8], width: u32, depth: Depth) {
    let width = width as usize;
    match depth {
        Depth::One | Depth::Eight => {
            for row in data.chunks_exact_mut(width.max(1)) {
                for x in 1..row.len() {
                    row[x] = row[x].wrapping_add(row[x - 1]);
                }
            }
        }
        Depth::Sixteen => {
            for row in data.chunks_exact_mut((width * 2).max(1)) {
                for x in 1..width {
                    let current = u16::from_be_bytes([row[x * 2], row[x * 2 + 1]]);
                    let previous = u16::from_be_bytes([row[x * 2 - 2], row[x * 2 - 1]]);
                    row[x * 2..x * 2 + 2]
                        .copy_from_slice(&current.wrapping_add(previous).to_be_bytes());
                }
            }
        }
        Depth::ThirtyTwo => {
            let mut interleaved = vec![0u8; width * 4];
            for row in data.chunks_exact_mut((width * 4).max(1)) {
                for x in 1..row.len() {
                    row[x] = row[x].wrapping_add(row[x - 1]);
                }
                for x in 0..width {
                    for byte in 0..4 {
                        interleaved[x * 4 + byte] = row[byte * width + x];
                    }
                }
                row.copy_from_slice(&interleaved);
            }
        }
    }
}
