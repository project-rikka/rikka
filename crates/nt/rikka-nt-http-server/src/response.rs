use std::fs::File;

use rikka_nt_abi::{Handle, NtStatus};
use rikka_nt_http::{Answer, Header, response_header};
use rikka_nt_kernel::subsystem::{Width, file_behind};

use crate::fields::{Reader, bytes_at};

const KNOWN_COUNT: usize = 30;

#[derive(Debug)]
pub(crate) enum Piece {
    Bytes(Vec<u8>),
    File { file: File, start: u64, len: u64 },
}

impl Piece {
    fn len(&self) -> u64 {
        match self {
            Self::Bytes(bytes) => bytes.len() as u64,
            Self::File { len, .. } => *len,
        }
    }
}

pub(crate) fn len_of(pieces: &[Piece]) -> u64 {
    pieces.iter().map(Piece::len).sum()
}

fn piece_at(from: &mut Reader) -> Result<Piece, NtStatus> {
    const MEMORY: u32 = 0;
    const FILE: u32 = 1;
    const TO_END: u64 = u64::MAX;
    from.align(8);
    let kind = from.word()?;
    from.align(8);
    let mut body = *from;
    from.skip(24);
    match kind {
        MEMORY => {
            let (address, len) = (body.pointer()?, body.word()?);
            bytes_at(address, len as usize).map(Piece::Bytes)
        }
        FILE => {
            let (start, len, handle) = (body.long()?, body.long()?, body.pointer()?);
            let file = File::from(file_behind(Handle(handle))?);
            let whole = file
                .metadata()
                .map_err(|_| NtStatus::INVALID_PARAMETER)?
                .len();
            let rest = whole
                .checked_sub(start)
                .ok_or(NtStatus::INVALID_PARAMETER)?;
            let len = if len == TO_END { rest } else { len };
            if len > rest {
                return Err(NtStatus::INVALID_PARAMETER);
            }
            Ok(Piece::File { file, start, len })
        }
        kind => {
            tracing::warn!(kind, "program answers with an unknown kind of data");
            Err(NtStatus::INVALID_PARAMETER)
        }
    }
}

pub(crate) fn pieces_at(width: Width, address: u64, count: u16) -> Result<Vec<Piece>, NtStatus> {
    let mut from = Reader::new(width, address);
    (0..count).map(|_| piece_at(&mut from)).collect()
}

fn headers_at(from: &mut Reader, width: Width) -> Result<Vec<Header>, NtStatus> {
    let mut headers = Vec::new();
    from.align_to_pointer();
    let (count, others) = (from.half()?, from.pointer()?);
    let _trailers = (from.half()?, from.pointer()?);
    for number in 0..KNOWN_COUNT {
        from.align_to_pointer();
        let (len, value) = (from.half()?, from.pointer()?);
        if let (Some(name), true) = (response_header(number), value != 0 && len != 0) {
            headers.push(Header {
                name: name.as_bytes().to_vec(),
                value: bytes_at(value, len.into())?,
            });
        }
    }
    let mut others = Reader::new(width, others);
    for _ in 0..count {
        others.align_to_pointer();
        let (name_len, value_len) = (others.half()?, others.half()?);
        let (name, value) = (others.pointer()?, others.pointer()?);
        headers.push(Header {
            name: bytes_at(name, name_len.into())?,
            value: bytes_at(value, value_len.into())?,
        });
    }
    Ok(headers)
}

fn is_clean(answer: &Answer) -> bool {
    let breaks_line = |bytes: &[u8]| bytes.iter().any(|byte| matches!(byte, b'\r' | b'\n' | 0));
    let mut headers = answer.headers.iter();
    !breaks_line(&answer.reason)
        && headers.all(|header| !breaks_line(&header.name) && !breaks_line(&header.value))
}

pub(crate) fn read(width: Width, address: u64) -> Result<(Answer, Vec<Piece>), NtStatus> {
    let mut from = Reader::new(width, address);
    let _flags = from.word()?;
    let _version = (from.half()?, from.half()?);
    let (status, reason_len) = (from.half()?, from.half()?);
    let reason = from.pointer()?;
    let headers = headers_at(&mut from, width)?;
    let (count, pieces) = (from.half()?, from.pointer()?);
    let answer = Answer {
        status,
        reason: bytes_at(reason, reason_len.into())?,
        headers,
        len: None,
        disconnects: false,
    };
    if !(100..1000).contains(&status) || !is_clean(&answer) {
        return Err(NtStatus::INVALID_PARAMETER);
    }
    Ok((answer, pieces_at(width, pieces, count)?))
}
