mod folder;
mod header;
mod lzx;
mod quantum;
mod search;

pub(crate) use search::{Window, locate};

use std::io::{self, Read, Seek};

use crate::compression::Compression;
use crate::encoding;
use crate::entry::{Entry, EntryKind};
use crate::error::{Error, Result};
use crate::mode;
use crate::password::Password;
use crate::path;
use crate::reader::{EntrySink, ReaderBackend};
use crate::timestamp;

use folder::{FolderStream, ReadSeek};
use header::{Cabinet, Member, Method, Placement};

const ATTRIBUTE_READ_ONLY: u16 = 0x01;
const ATTRIBUTE_EXECUTE: u16 = 0x40;
const ATTRIBUTE_NAME_IS_UTF: u16 = 0x80;
const WRITABLE_MODE: u32 = 0o644;
const READ_ONLY_MODE: u32 = 0o444;
const EXECUTE_BITS: u32 = 0o111;

pub(crate) struct CabReader<R: Read + Seek> {
    source: R,
    cabinet: Cabinet,
    entries: Vec<Entry>,
    folder_ends: Vec<u64>,
    open: Option<FolderStream>,
}

impl<R: Read + Seek> CabReader<R> {
    pub(crate) fn new(mut source: R) -> Result<CabReader<R>> {
        let cabinet = header::read(&mut source)?;

        let entries = cabinet
            .members
            .iter()
            .map(|member| read_entry(member, &cabinet))
            .collect();
        let mut folder_ends = vec![0; cabinet.folders.len()];
        for member in &cabinet.members {
            if let Placement::Folder(folder) = member.placement {
                let end = u64::from(member.offset) + u64::from(member.size);
                folder_ends[folder] = folder_ends[folder].max(end);
            }
        }

        Ok(CabReader {
            source,
            cabinet,
            entries,
            folder_ends,
            open: None,
        })
    }

    fn take_stream_at(&mut self, folder: usize, offset: u64) -> Result<FolderStream> {
        let mut stream = match self.open.take() {
            Some(stream) if stream.index() == folder && stream.position() <= offset => stream,
            _ => FolderStream::new(
                folder,
                &self.cabinet.folders[folder],
                self.folder_ends[folder],
                self.cabinet.data_reserve,
            )?,
        };
        stream.skip(&mut self.source, offset - stream.position())?;
        Ok(stream)
    }
}

impl<R: Read + Seek> ReaderBackend for CabReader<R> {
    fn entries(&self) -> &[Entry] {
        &self.entries
    }

    fn read_entries(
        &mut self,
        indices: &[usize],
        _password: &Password,
        each: &mut EntrySink<'_>,
    ) -> Result<()> {
        for &index in indices {
            let member = &self.cabinet.members[index];
            let Placement::Folder(folder) = member.placement else {
                return Err(Error::Unsupported(format!(
                    "entry \"{}\" continues in another cabinet of its set",
                    self.entries[index].name
                )));
            };
            let (offset, size) = (u64::from(member.offset), u64::from(member.size));

            let mut stream = self.take_stream_at(folder, offset)?;
            let mut reader = EntryReader {
                stream: &mut stream,
                source: &mut self.source,
                remaining: size,
            };
            let outcome = each(index, &mut reader);
            if let Some(failure) = stream.take_failure() {
                return Err(failure);
            }
            self.open = Some(stream);
            outcome?;
        }
        Ok(())
    }
}

struct EntryReader<'a> {
    stream: &'a mut FolderStream,
    source: &'a mut dyn ReadSeek,
    remaining: u64,
}

impl Read for EntryReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.remaining == 0 || buf.is_empty() {
            return Ok(0);
        }
        let wanted = buf
            .len()
            .min(usize::try_from(self.remaining).unwrap_or(usize::MAX));
        let count = self.stream.read(self.source, &mut buf[..wanted])?;
        if count == 0 {
            return Err(self.stream.fail(Error::Damaged(
                "cabinet is malformed: a folder ends inside an entry".to_owned(),
            )));
        }
        self.remaining -= count as u64;
        Ok(count)
    }
}

fn read_entry(member: &Member, cabinet: &Cabinet) -> Entry {
    let name = match member.attributes & ATTRIBUTE_NAME_IS_UTF != 0 {
        true => String::from_utf8_lossy(&member.name).into_owned(),
        false => encoding::decode_name(&member.name),
    };

    let mut entry = Entry::new(path::normalize(&name), EntryKind::File);
    entry.size = u64::from(member.size);
    entry.modified = timestamp::from_dos_fields(member.date, member.time);
    entry.mode = Some(mode_of(member.attributes));
    entry.compression = match member.placement {
        Placement::Folder(folder) => Some(compression_of(cabinet.folders[folder].method)),
        Placement::Spanning => None,
    };
    entry
}

fn mode_of(attributes: u16) -> u32 {
    let mut permissions = match attributes & ATTRIBUTE_READ_ONLY != 0 {
        true => READ_ONLY_MODE,
        false => WRITABLE_MODE,
    };
    if attributes & ATTRIBUTE_EXECUTE != 0 {
        permissions |= EXECUTE_BITS;
    }
    mode::S_IFREG | permissions
}

fn compression_of(method: Method) -> Compression {
    match method {
        Method::Stored => Compression::Stored,
        Method::MsZip => Compression::MsZip,
        Method::Quantum { .. } => Compression::Quantum,
        Method::Lzx { .. } => Compression::Lzx,
        Method::Unknown(_) => Compression::Unknown,
    }
}
