use std::io::{self, Read, Seek, SeekFrom};

use crate::error::Result;
use crate::reader::cab::header::{self, Fields, HEADER_LEN, SIGNATURE, VERSION};

const SCAN_CHUNK: usize = 64 * 1024;
const OVERLAP: usize = SIGNATURE.len() - 1;

pub(crate) struct Window<R> {
    inner: R,
    start: u64,
    len: u64,
    position: u64,
}

impl<R: Read + Seek> Window<R> {
    pub(crate) fn new(mut inner: R, start: u64) -> io::Result<Window<R>> {
        let end = inner.seek(SeekFrom::End(0))?;
        inner.seek(SeekFrom::Start(start))?;
        Ok(Window {
            inner,
            start,
            len: end.saturating_sub(start),
            position: 0,
        })
    }
}

impl<R: Read> Read for Window<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let left = usize::try_from(self.len.saturating_sub(self.position)).unwrap_or(usize::MAX);
        let wanted = buf.len().min(left);
        let count = self.inner.read(&mut buf[..wanted])?;
        self.position += count as u64;
        Ok(count)
    }
}

impl<R: Seek> Seek for Window<R> {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        let target = match position {
            SeekFrom::Start(offset) => Some(offset),
            SeekFrom::End(delta) => self.len.checked_add_signed(delta),
            SeekFrom::Current(delta) => self.position.checked_add_signed(delta),
        }
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "seek before the cabinet"))?;
        self.inner.seek(SeekFrom::Start(self.start + target))?;
        self.position = target;
        Ok(target)
    }

    fn stream_position(&mut self) -> io::Result<u64> {
        Ok(self.position)
    }
}

pub(crate) fn locate<R: Read + Seek>(source: &mut R) -> Result<Vec<u64>> {
    let size = source.seek(SeekFrom::End(0))?;
    let mut found = Vec::new();
    let mut chunk = vec![0; SCAN_CHUNK];
    let mut position = 0;

    'scan: while position < size {
        source.seek(SeekFrom::Start(position))?;
        let filled = fill(source, &mut chunk)?;
        if filled < SIGNATURE.len() {
            break;
        }
        let mut at = 0;
        while let Some(hit) = chunk[at..filled]
            .windows(SIGNATURE.len())
            .position(|window| window == SIGNATURE)
        {
            let offset = position + (at + hit) as u64;
            if let Some(end) = probe(source, offset, size)? {
                found.push(offset);
                position = end;
                continue 'scan;
            }
            at += hit + 1;
        }
        position += (filled - OVERLAP) as u64;
    }
    Ok(found)
}

fn probe<R: Read + Seek>(source: &mut R, offset: u64, size: u64) -> Result<Option<u64>> {
    source.seek(SeekFrom::Start(offset))?;
    let mut bytes = [0; HEADER_LEN];
    if fill(source, &mut bytes)? < HEADER_LEN {
        return Ok(None);
    }
    let Some(fields) = Fields::parse(&bytes) else {
        return Ok(None);
    };
    let len = u64::from(fields.cabinet_len);
    let sane = fields.version == VERSION
        && len >= HEADER_LEN as u64
        && offset + len <= size
        && u64::from(fields.files_offset) < len
        && fields.folder_count > 0
        && fields.file_count > 0;
    if !sane {
        return Ok(None);
    }
    let parsed = header::read(&mut Window::new(&mut *source, offset)?);
    Ok(parsed.is_ok().then_some(offset + len))
}

fn fill<R: Read>(source: &mut R, buf: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        match source.read(&mut buf[filled..]) {
            Ok(0) => break,
            Ok(count) => filled += count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(filled)
}
