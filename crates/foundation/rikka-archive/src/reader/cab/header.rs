use std::io::{self, Read, Seek, SeekFrom};

use crate::error::{Error, Result};

pub(crate) const SIGNATURE: [u8; 4] = *b"MSCF";
pub(crate) const HEADER_LEN: usize = 36;
pub(crate) const VERSION: [u8; 2] = [3, 1];

const FLAG_PREVIOUS_CABINET: u16 = 0x0001;
const FLAG_NEXT_CABINET: u16 = 0x0002;
const FLAG_RESERVE_PRESENT: u16 = 0x0004;
const MAX_HEADER_RESERVE: u16 = 60_000;
const FOLDER_LEN: usize = 8;
const FILE_LEN: usize = 16;
const MAX_NAME_LEN: usize = 256;
const FIRST_CONTINUED_FOLDER: u16 = 0xFFFD;
const COMPRESSION_MASK: u16 = 0x000F;
const QUANTUM_WINDOW_BITS: std::ops::RangeInclusive<u8> = 10..=21;
const LZX_WINDOW_BITS: std::ops::RangeInclusive<u8> = 15..=21;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Fields {
    pub(crate) cabinet_len: u32,
    pub(crate) files_offset: u32,
    pub(crate) version: [u8; 2],
    pub(crate) folder_count: u16,
    pub(crate) file_count: u16,
    pub(crate) flags: u16,
}

impl Fields {
    pub(crate) fn parse(header: &[u8; HEADER_LEN]) -> Option<Fields> {
        (header[..4] == SIGNATURE && le32(header, 4) == 0).then(|| Fields {
            cabinet_len: le32(header, 8),
            files_offset: le32(header, 16),
            version: [header[24], header[25]],
            folder_count: le16(header, 26),
            file_count: le16(header, 28),
            flags: le16(header, 30),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Method {
    Stored,
    MsZip,
    Quantum { window_bits: u8 },
    Lzx { window_bits: u8 },
    Unknown(u16),
}

impl Method {
    fn from_raw(raw: u16) -> Method {
        let window_bits = ((raw >> 8) & 0x1F) as u8;
        match raw & COMPRESSION_MASK {
            0 => Method::Stored,
            1 => Method::MsZip,
            2 if QUANTUM_WINDOW_BITS.contains(&window_bits) => Method::Quantum { window_bits },
            3 if LZX_WINDOW_BITS.contains(&window_bits) => Method::Lzx { window_bits },
            _ => Method::Unknown(raw),
        }
    }
}

#[derive(Debug)]
pub(crate) struct Folder {
    pub(crate) data_offset: u64,
    pub(crate) blocks: u16,
    pub(crate) method: Method,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Placement {
    Folder(usize),
    Spanning,
}

#[derive(Debug)]
pub(crate) struct Member {
    pub(crate) name: Vec<u8>,
    pub(crate) size: u32,
    pub(crate) offset: u32,
    pub(crate) placement: Placement,
    pub(crate) date: u16,
    pub(crate) time: u16,
    pub(crate) attributes: u16,
}

#[derive(Debug)]
pub(crate) struct Cabinet {
    pub(crate) data_reserve: u8,
    pub(crate) folders: Vec<Folder>,
    pub(crate) members: Vec<Member>,
}

pub(crate) fn read<R: Read + Seek>(source: &mut R) -> Result<Cabinet> {
    let size = source.seek(SeekFrom::End(0))?;
    source.seek(SeekFrom::Start(0))?;

    let header: [u8; HEADER_LEN] = read_array(source)?;
    let fields = Fields::parse(&header).ok_or(Error::UnknownFormat)?;

    let (folder_reserve, data_reserve) = if fields.flags & FLAG_RESERVE_PRESENT != 0 {
        let reserve: [u8; 4] = read_array(source)?;
        let header_reserve = le16(&reserve, 0);
        if header_reserve > MAX_HEADER_RESERVE {
            return Err(damaged("its header reserve is too large"));
        }
        source.seek(SeekFrom::Current(i64::from(header_reserve)))?;
        (usize::from(reserve[2]), reserve[3])
    } else {
        (0, 0)
    };
    for flag in [FLAG_PREVIOUS_CABINET, FLAG_NEXT_CABINET] {
        if fields.flags & flag != 0 {
            skip_name(source)?;
            skip_name(source)?;
        }
    }

    let folder_len = FOLDER_LEN + folder_reserve;
    let table = read_table(
        source,
        size,
        usize::from(fields.folder_count) * folder_len,
        "folder table",
    )?;
    let folders = table
        .chunks_exact(folder_len)
        .map(|entry| Folder {
            data_offset: u64::from(le32(entry, 0)),
            blocks: le16(entry, 4),
            method: Method::from_raw(le16(entry, 6)),
        })
        .collect::<Vec<_>>();

    let files_offset = u64::from(fields.files_offset);
    if files_offset > size {
        return Err(damaged("its file table lies beyond its end"));
    }
    source.seek(SeekFrom::Start(files_offset))?;
    let longest = usize::from(fields.file_count) * (FILE_LEN + MAX_NAME_LEN);
    let available = usize::try_from(size - files_offset).unwrap_or(usize::MAX);
    let table = read_table(source, size, longest.min(available), "file table")?;

    let previous = fields.flags & FLAG_PREVIOUS_CABINET != 0;
    let mut members = Vec::with_capacity(usize::from(fields.file_count));
    let mut rest = table.as_slice();
    for _ in 0..fields.file_count {
        let (member, after) = parse_member(rest, folders.len(), previous)?;
        members.push(member);
        rest = after;
    }

    Ok(Cabinet {
        data_reserve,
        folders,
        members,
    })
}

fn parse_member(bytes: &[u8], folders: usize, previous: bool) -> Result<(Member, &[u8])> {
    let truncated = || damaged("its file table is truncated");
    let (fixed, rest) = bytes.split_at_checked(FILE_LEN).ok_or_else(truncated)?;
    let terminator = rest
        .iter()
        .take(MAX_NAME_LEN)
        .position(|&byte| byte == 0)
        .ok_or_else(truncated)?;

    let folder = le16(fixed, 8);
    let placement = match folder {
        FIRST_CONTINUED_FOLDER.. => Placement::Spanning,
        0 if previous => Placement::Spanning,
        index if usize::from(index) < folders => Placement::Folder(usize::from(index)),
        index => {
            return Err(damaged(&format!(
                "a file names folder {index} of {folders}"
            )));
        }
    };

    let member = Member {
        name: rest[..terminator].to_vec(),
        size: le32(fixed, 0),
        offset: le32(fixed, 4),
        placement,
        date: le16(fixed, 10),
        time: le16(fixed, 12),
        attributes: le16(fixed, 14),
    };
    Ok((member, &rest[terminator + 1..]))
}

fn read_table<R: Read + Seek>(
    source: &mut R,
    size: u64,
    len: usize,
    what: &str,
) -> Result<Vec<u8>> {
    let start = source.stream_position()?;
    if start.saturating_add(len as u64) > size {
        return Err(damaged(&format!("its {what} is truncated")));
    }
    let mut table = vec![0; len];
    source.read_exact(&mut table).map_err(truncation)?;
    Ok(table)
}

fn skip_name<R: Read>(source: &mut R) -> Result<()> {
    for _ in 0..MAX_NAME_LEN {
        let [byte] = read_array(source)?;
        if byte == 0 {
            return Ok(());
        }
    }
    Err(damaged("a cabinet set name is too long"))
}

fn read_array<const N: usize, R: Read>(source: &mut R) -> Result<[u8; N]> {
    let mut bytes = [0; N];
    source.read_exact(&mut bytes).map_err(truncation)?;
    Ok(bytes)
}

fn truncation(error: io::Error) -> Error {
    match error.kind() {
        io::ErrorKind::UnexpectedEof => damaged("its header is truncated"),
        _ => Error::Io(error),
    }
}

fn damaged(reason: &str) -> Error {
    Error::Damaged(format!("cabinet is malformed: {reason}"))
}

pub(crate) fn le16(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

pub(crate) fn le32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}
