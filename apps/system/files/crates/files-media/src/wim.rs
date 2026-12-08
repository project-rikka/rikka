use std::io::{self, Read, Seek, SeekFrom, Write};

use crate::error::Error;

const MAGIC: &[u8; 8] = b"MSWIM\0\0\0";
const HEADER_SIZE: usize = 208;
const RESOURCE_SIZE: usize = 24;
const BLOB_SIZE: usize = 50;
const COPY_BUFFER: usize = 1024 * 1024;
const LARGEST_BLOB_TABLE: u64 = 1 << 30;
const LARGEST_XML: u64 = 64 << 20;

const FLAG_FREE: u8 = 0x01;
const FLAG_METADATA: u8 = 0x02;
const FLAG_COMPRESSED: u8 = 0x04;
const FLAG_SOLID: u8 = 0x10;
const HEADER_SPANNED: u32 = 0x0000_0008;
const HEADER_WRITE_IN_PROGRESS: u32 = 0x0000_0040;

const AT_FLAGS: usize = 16;
const AT_PART: usize = 40;
const AT_TOTAL: usize = 42;
const AT_BLOB_TABLE: usize = 48;
const AT_XML: usize = 72;
const AT_BOOT_METADATA: usize = 96;
const AT_BOOT_INDEX: usize = 120;
const AT_INTEGRITY: usize = 124;

const TOTAL_BYTES_OPEN: &str = "<TOTALBYTES>";
const TOTAL_BYTES_CLOSE: &str = "</TOTALBYTES>";
const BYTE_ORDER_MARK: u16 = 0xFEFF;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Resource {
    stored: u64,
    flags: u8,
    offset: u64,
    original: u64,
}

impl Resource {
    fn parse(bytes: &[u8]) -> Resource {
        let mut stored = [0; 8];
        stored[..7].copy_from_slice(&bytes[..7]);
        Resource {
            stored: u64::from_le_bytes(stored),
            flags: bytes[7],
            offset: u64::from_le_bytes(eight(&bytes[8..16])),
            original: u64::from_le_bytes(eight(&bytes[16..24])),
        }
    }

    fn encode(self) -> [u8; RESOURCE_SIZE] {
        let mut bytes = [0; RESOURCE_SIZE];
        bytes[..7].copy_from_slice(&self.stored.to_le_bytes()[..7]);
        bytes[7] = self.flags;
        bytes[8..16].copy_from_slice(&self.offset.to_le_bytes());
        bytes[16..24].copy_from_slice(&self.original.to_le_bytes());
        bytes
    }

    fn moved(self, offset: u64) -> Resource {
        Resource { offset, ..self }
    }

    fn uncompressed(flags: u8, offset: u64, length: u64) -> Resource {
        Resource {
            stored: length,
            flags: flags & !FLAG_COMPRESSED,
            offset,
            original: length,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Blob {
    resource: Resource,
    refcount: u32,
    hash: [u8; 20],
}

impl Blob {
    fn parse(bytes: &[u8; BLOB_SIZE]) -> Blob {
        let mut hash = [0; 20];
        hash.copy_from_slice(&bytes[30..50]);
        Blob {
            resource: Resource::parse(&bytes[..RESOURCE_SIZE]),
            refcount: u32::from_le_bytes([bytes[26], bytes[27], bytes[28], bytes[29]]),
            hash,
        }
    }

    fn encode(self, resource: Resource, part: u16) -> [u8; BLOB_SIZE] {
        let mut bytes = [0; BLOB_SIZE];
        bytes[..RESOURCE_SIZE].copy_from_slice(&resource.encode());
        bytes[24..26].copy_from_slice(&part.to_le_bytes());
        bytes[26..30].copy_from_slice(&self.refcount.to_le_bytes());
        bytes[30..50].copy_from_slice(&self.hash);
        bytes
    }

    fn is_metadata(&self) -> bool {
        self.resource.flags & FLAG_METADATA != 0
    }
}

struct Header {
    raw: [u8; HEADER_SIZE],
    blob_table: Resource,
    xml: Resource,
    boot_index: u32,
}

impl Header {
    fn read(source: &mut impl Read) -> Result<Header, Error> {
        let mut raw = [0; HEADER_SIZE];
        source.read_exact(&mut raw).map_err(read_error)?;
        if &raw[..8] != MAGIC {
            return Err(Error::Wim("bad magic".to_owned()));
        }
        let size = u32::from_le_bytes([raw[8], raw[9], raw[10], raw[11]]);
        if size as usize != HEADER_SIZE {
            return Err(Error::Wim(format!("unexpected header size {size}")));
        }
        let total = u16::from_le_bytes([raw[AT_TOTAL], raw[AT_TOTAL + 1]]);
        if total != 1 {
            return Err(Error::Wim("already split".to_owned()));
        }
        Ok(Header {
            blob_table: Resource::parse(&raw[AT_BLOB_TABLE..AT_BLOB_TABLE + RESOURCE_SIZE]),
            xml: Resource::parse(&raw[AT_XML..AT_XML + RESOURCE_SIZE]),
            boot_index: u32::from_le_bytes(four(&raw[AT_BOOT_INDEX..AT_BOOT_INDEX + 4])),
            raw,
        })
    }

    fn for_part(&self, part: Part) -> [u8; HEADER_SIZE] {
        let mut raw = self.raw;
        let flags = u32::from_le_bytes(four(&raw[AT_FLAGS..AT_FLAGS + 4]));
        let flags = (flags | HEADER_SPANNED) & !HEADER_WRITE_IN_PROGRESS;
        raw[AT_FLAGS..AT_FLAGS + 4].copy_from_slice(&flags.to_le_bytes());
        raw[AT_PART..AT_PART + 2].copy_from_slice(&part.number.to_le_bytes());
        raw[AT_TOTAL..AT_TOTAL + 2].copy_from_slice(&part.total.to_le_bytes());
        raw[AT_BLOB_TABLE..AT_BLOB_TABLE + RESOURCE_SIZE]
            .copy_from_slice(&part.blob_table.encode());
        raw[AT_XML..AT_XML + RESOURCE_SIZE].copy_from_slice(&part.xml.encode());
        raw[AT_BOOT_METADATA..AT_BOOT_METADATA + RESOURCE_SIZE]
            .copy_from_slice(&part.boot_metadata.encode());
        raw[AT_INTEGRITY..AT_INTEGRITY + RESOURCE_SIZE]
            .copy_from_slice(&Resource::default().encode());
        raw
    }
}

#[derive(Clone, Copy)]
struct Part {
    number: u16,
    total: u16,
    blob_table: Resource,
    xml: Resource,
    boot_metadata: Resource,
}

pub fn split_wim<R, W>(
    source: &mut R,
    part_limit: u64,
    mut open: impl FnMut(u16) -> io::Result<W>,
    mut copied: impl FnMut(u64) -> Result<(), Error>,
) -> Result<Vec<W>, Error>
where
    R: Read + Seek,
    W: Write,
{
    let Prepared {
        header,
        xml,
        parts,
        total,
    } = prepare(source, part_limit)?;
    let mut buffer = vec![0; COPY_BUFFER];
    let mut finished = Vec::with_capacity(parts.len());
    let mut done = 0;
    for (index, members) in parts.iter().enumerate() {
        let number = u16::try_from(index + 1).unwrap_or(total);
        let mut offset = HEADER_SIZE as u64;
        let mut table = Vec::with_capacity(members.len() * BLOB_SIZE);
        let mut boot_metadata = Resource::default();
        let mut metadata_seen = 0;
        for blob in members {
            let moved = blob.resource.moved(offset);
            if blob.is_metadata() {
                metadata_seen += 1;
                if number == 1 && metadata_seen == header.boot_index {
                    boot_metadata = moved;
                }
            }
            table.extend_from_slice(&blob.encode(moved, number));
            offset += blob.resource.stored;
        }
        let blob_table =
            Resource::uncompressed(header.blob_table.flags, offset, table.len() as u64);
        offset += table.len() as u64;
        let part_xml = with_total_bytes(&xml, offset)?;
        let xml_resource = Resource::uncompressed(header.xml.flags, offset, part_xml.len() as u64);
        let header_bytes = header.for_part(Part {
            number,
            total,
            blob_table,
            xml: xml_resource,
            boot_metadata,
        });

        let mut out = open(number).map_err(write_error)?;
        out.write_all(&header_bytes).map_err(write_error)?;
        for blob in members {
            copy_range(source, &mut out, &mut buffer, blob.resource, |written| {
                copied(done + written)
            })?;
            done += blob.resource.stored;
        }
        out.write_all(&table).map_err(write_error)?;
        out.write_all(&part_xml).map_err(write_error)?;
        out.flush().map_err(write_error)?;
        finished.push(out);
    }
    Ok(finished)
}

struct Prepared {
    header: Header,
    xml: Vec<u8>,
    parts: Vec<Vec<Blob>>,
    total: u16,
}

pub(crate) fn check_splittable(
    source: &mut (impl Read + Seek),
    part_limit: u64,
) -> Result<(), Error> {
    prepare(source, part_limit).map(drop)
}

fn prepare(source: &mut (impl Read + Seek), part_limit: u64) -> Result<Prepared, Error> {
    let header = Header::read(source)?;
    let blobs = read_blobs(source, header.blob_table)?;
    if blobs
        .iter()
        .any(|blob| blob.resource.flags & FLAG_SOLID != 0)
    {
        return Err(Error::Wim("solid resources cannot be split".to_owned()));
    }
    if blobs
        .iter()
        .any(|blob| blob.resource.stored + HEADER_SIZE as u64 > part_limit)
    {
        return Err(Error::Wim("a resource is larger than one part".to_owned()));
    }
    let xml = read_resource(source, header.xml, LARGEST_XML)?;
    let parts = assign(&blobs, part_limit);
    let total = u16::try_from(parts.len())
        .map_err(|_| Error::Wim(format!("{} parts are too many", parts.len())))?;
    Ok(Prepared {
        header,
        xml,
        parts,
        total,
    })
}

#[must_use]
pub fn swm_name(stem: &str, part: u16) -> String {
    match part {
        1 => format!("{stem}.swm"),
        part => format!("{stem}{part}.swm"),
    }
}

fn read_blobs(source: &mut (impl Read + Seek), table: Resource) -> Result<Vec<Blob>, Error> {
    let bytes = read_resource(source, table, LARGEST_BLOB_TABLE)?;
    let (entries, rest) = bytes.as_chunks::<BLOB_SIZE>();
    if !rest.is_empty() {
        return Err(Error::Wim("blob table length".to_owned()));
    }
    Ok(entries
        .iter()
        .map(Blob::parse)
        .filter(|blob| blob.resource.flags & FLAG_FREE == 0)
        .collect())
}

fn read_resource(
    source: &mut (impl Read + Seek),
    resource: Resource,
    largest: u64,
) -> Result<Vec<u8>, Error> {
    if resource.flags & FLAG_COMPRESSED != 0 {
        return Err(Error::Wim("compressed table".to_owned()));
    }
    let length = usize::try_from(resource.stored)
        .ok()
        .filter(|_| resource.stored <= largest)
        .ok_or_else(|| Error::Wim("table too large".to_owned()))?;
    let mut bytes = vec![0; length];
    source
        .seek(SeekFrom::Start(resource.offset))
        .map_err(read_error)?;
    source.read_exact(&mut bytes).map_err(read_error)?;
    Ok(bytes)
}

fn assign(blobs: &[Blob], limit: u64) -> Vec<Vec<Blob>> {
    let mut first: Vec<Blob> = blobs.iter().copied().filter(Blob::is_metadata).collect();
    let mut data: Vec<Blob> = blobs
        .iter()
        .copied()
        .filter(|blob| !blob.is_metadata())
        .collect();
    data.sort_by_key(|blob| blob.resource.offset);

    let mut size = HEADER_SIZE as u64 + first.iter().map(|blob| blob.resource.stored).sum::<u64>();
    let mut parts = Vec::new();
    let mut current = std::mem::take(&mut first);
    for blob in data {
        if !current.is_empty() && size + blob.resource.stored > limit {
            parts.push(std::mem::take(&mut current));
            size = HEADER_SIZE as u64;
        }
        size += blob.resource.stored;
        current.push(blob);
    }
    if !current.is_empty() || parts.is_empty() {
        parts.push(current);
    }
    parts
}

fn copy_range<W: Write>(
    source: &mut (impl Read + Seek),
    out: &mut W,
    buffer: &mut [u8],
    resource: Resource,
    mut copied: impl FnMut(u64) -> Result<(), Error>,
) -> Result<(), Error> {
    source
        .seek(SeekFrom::Start(resource.offset))
        .map_err(read_error)?;
    let mut remaining = resource.stored;
    while remaining > 0 {
        let step = remaining.min(buffer.len() as u64) as usize;
        source.read_exact(&mut buffer[..step]).map_err(read_error)?;
        out.write_all(&buffer[..step]).map_err(write_error)?;
        remaining -= step as u64;
        copied(resource.stored - remaining)?;
    }
    Ok(())
}

fn with_total_bytes(xml: &[u8], total: u64) -> Result<Vec<u8>, Error> {
    let (pairs, rest) = xml.as_chunks::<2>();
    if !rest.is_empty() {
        return Err(Error::Wim("odd XML length".to_owned()));
    }
    let units: Vec<u16> = pairs.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
    let marked = units.first() == Some(&BYTE_ORDER_MARK);
    let text = String::from_utf16(if marked { &units[1..] } else { &units })
        .map_err(|_| Error::Wim("XML is not UTF-16".to_owned()))?;
    let rewritten = match (text.find(TOTAL_BYTES_OPEN), text.find(TOTAL_BYTES_CLOSE)) {
        (Some(open), Some(close)) if open < close => format!(
            "{}{TOTAL_BYTES_OPEN}{total}{}",
            &text[..open],
            &text[close..]
        ),
        _ => text,
    };
    let mut bytes = Vec::with_capacity(xml.len() + 16);
    if marked {
        bytes.extend_from_slice(&BYTE_ORDER_MARK.to_le_bytes());
    }
    for unit in rewritten.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    Ok(bytes)
}

fn eight(bytes: &[u8]) -> [u8; 8] {
    let mut out = [0; 8];
    out.copy_from_slice(bytes);
    out
}

fn four(bytes: &[u8]) -> [u8; 4] {
    let mut out = [0; 4];
    out.copy_from_slice(bytes);
    out
}

fn read_error(error: io::Error) -> Error {
    Error::Read(error.to_string())
}

fn write_error(error: io::Error) -> Error {
    Error::Write(error.to_string())
}
