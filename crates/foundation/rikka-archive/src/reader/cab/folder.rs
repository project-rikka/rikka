use std::io::{self, Read, Seek, SeekFrom};

use rikka_deflate::Inflater;

use crate::error::{Error, Result};
use crate::reader::cab::header::{Folder, Method, le16, le32};
use crate::reader::cab::lzx::Lzx;
use crate::reader::cab::quantum::Quantum;

pub(crate) const FRAME: usize = 32_768;

const MAX_COMPRESSED: usize = FRAME + 6_144;
const DATA_HEADER_LEN: usize = 8;
const MSZIP_SIGNATURE: &[u8; 2] = b"CK";
const QUANTUM_TRAILER: u8 = 0xFF;
const PADDING_ALLOWANCE: usize = 4;

pub(crate) trait ReadSeek: Read + Seek {}

impl<T: Read + Seek + ?Sized> ReadSeek for T {}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Malformed;

struct BlockCursor {
    next: u64,
    remaining: u16,
    reserve: u8,
    trailer: Option<u8>,
}

impl BlockCursor {
    fn read(&mut self, source: &mut dyn ReadSeek, payload: &mut Vec<u8>) -> Result<Option<usize>> {
        if self.remaining == 0 {
            return Ok(None);
        }
        if source.stream_position()? != self.next {
            source.seek(SeekFrom::Start(self.next))?;
        }

        let mut header = [0; DATA_HEADER_LEN];
        source.read_exact(&mut header).map_err(truncation)?;
        let checksum = le32(&header, 0);
        let compressed = usize::from(le16(&header, 4));
        let uncompressed = usize::from(le16(&header, 6));
        if uncompressed == 0 {
            return Err(Error::Unsupported(
                "a data block continues in another cabinet of its set".to_owned(),
            ));
        }
        if compressed > MAX_COMPRESSED || uncompressed > FRAME {
            return Err(damaged("a data block is larger than cabinets allow"));
        }

        source.seek(SeekFrom::Current(i64::from(self.reserve)))?;
        payload.clear();
        payload.resize(compressed, 0);
        source.read_exact(payload).map_err(truncation)?;
        if checksum != 0 && block_checksum(payload, &header[4..]) != checksum {
            return Err(damaged("a data block does not match its checksum"));
        }

        if let Some(trailer) = self.trailer {
            payload.push(trailer);
        }
        self.next += (DATA_HEADER_LEN + usize::from(self.reserve) + compressed) as u64;
        self.remaining -= 1;
        Ok(Some(uncompressed))
    }
}

fn block_checksum(payload: &[u8], sizes: &[u8]) -> u32 {
    checksum(sizes, checksum(payload, 0))
}

fn checksum(bytes: &[u8], seed: u32) -> u32 {
    let (words, remainder) = bytes.as_chunks::<4>();
    let mut sum = seed;
    for &word in words {
        sum ^= u32::from_le_bytes(word);
    }
    let tail = remainder
        .iter()
        .fold(0u32, |tail, &byte| tail << 8 | u32::from(byte));
    sum ^ tail
}

#[derive(Default)]
struct Input {
    bytes: Vec<u8>,
    position: usize,
    ended: bool,
    padding: usize,
}

pub(crate) struct Feed<'a> {
    input: &'a mut Input,
    blocks: &'a mut BlockCursor,
    source: &'a mut dyn ReadSeek,
    failure: Option<Error>,
}

impl Feed<'_> {
    #[inline]
    pub(crate) fn byte(&mut self) -> u8 {
        match self.input.bytes.get(self.input.position) {
            Some(&byte) => {
                self.input.position += 1;
                byte
            }
            None => self.next_block_byte(),
        }
    }

    #[cold]
    fn next_block_byte(&mut self) -> u8 {
        while !self.input.ended {
            match self.blocks.read(self.source, &mut self.input.bytes) {
                Ok(Some(_)) => {
                    if let Some(&byte) = self.input.bytes.first() {
                        self.input.position = 1;
                        return byte;
                    }
                }
                Ok(None) => self.input.ended = true,
                Err(error) => {
                    self.failure = Some(error);
                    self.input.ended = true;
                }
            }
        }
        self.input.padding += 1;
        0
    }

    pub(crate) fn is_overrun(&self) -> bool {
        self.input.padding > PADDING_ALLOWANCE
    }
}

enum Codec {
    Stored,
    MsZip {
        inflater: Inflater,
        window: Vec<u8>,
        payload: Vec<u8>,
    },
    Lzx(Box<Lzx>),
    Quantum(Box<Quantum>),
}

impl Codec {
    fn name(&self) -> &'static str {
        match self {
            Codec::Stored => "stored",
            Codec::MsZip { .. } => "MSZIP",
            Codec::Lzx(_) => "LZX",
            Codec::Quantum(_) => "Quantum",
        }
    }
}

pub(crate) struct FolderStream {
    index: usize,
    codec: Codec,
    blocks: BlockCursor,
    input: Input,
    frame: Vec<u8>,
    taken: usize,
    position: u64,
    produced: u64,
    end: u64,
    failure: Option<Error>,
}

impl FolderStream {
    pub(crate) fn new(index: usize, folder: &Folder, end: u64, data_reserve: u8) -> Result<Self> {
        let codec = match folder.method {
            Method::Stored => Codec::Stored,
            Method::MsZip => Codec::MsZip {
                inflater: Inflater::new(),
                window: Vec::with_capacity(2 * FRAME),
                payload: Vec::new(),
            },
            Method::Lzx { window_bits } => Codec::Lzx(Box::new(Lzx::new(window_bits))),
            Method::Quantum { window_bits } => Codec::Quantum(Box::new(Quantum::new(window_bits))),
            Method::Unknown(raw) => {
                return Err(Error::Unsupported(format!(
                    "cabinet compression type {raw:#06x}"
                )));
            }
        };
        let trailer = matches!(codec, Codec::Quantum(_)).then_some(QUANTUM_TRAILER);

        Ok(FolderStream {
            index,
            blocks: BlockCursor {
                next: folder.data_offset,
                remaining: folder.blocks,
                reserve: data_reserve,
                trailer,
            },
            codec,
            input: Input::default(),
            frame: Vec::new(),
            taken: 0,
            position: 0,
            produced: 0,
            end,
            failure: None,
        })
    }

    pub(crate) fn index(&self) -> usize {
        self.index
    }

    pub(crate) fn position(&self) -> u64 {
        self.position
    }

    pub(crate) fn take_failure(&mut self) -> Option<Error> {
        self.failure.take()
    }

    pub(crate) fn fail(&mut self, error: Error) -> io::Error {
        let kind = match &error {
            Error::Io(error) => error.kind(),
            _ => io::ErrorKind::InvalidData,
        };
        let message = error.to_string();
        self.failure = Some(error);
        io::Error::new(kind, message)
    }

    pub(crate) fn skip(&mut self, source: &mut dyn ReadSeek, mut count: u64) -> Result<()> {
        while count > 0 {
            if self.taken == self.frame.len() {
                self.next_frame(source)?;
                if self.frame.is_empty() {
                    return Err(damaged("an entry lies beyond its folder's data"));
                }
            }
            let step =
                (self.frame.len() - self.taken).min(usize::try_from(count).unwrap_or(usize::MAX));
            self.taken += step;
            self.position += step as u64;
            count -= step as u64;
        }
        Ok(())
    }

    pub(crate) fn read(&mut self, source: &mut dyn ReadSeek, buf: &mut [u8]) -> io::Result<usize> {
        if let Some(failure) = &self.failure {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                failure.to_string(),
            ));
        }
        if self.taken == self.frame.len() {
            if let Err(error) = self.next_frame(source) {
                return Err(self.fail(error));
            }
            if self.frame.is_empty() {
                return Ok(0);
            }
        }
        let count = buf.len().min(self.frame.len() - self.taken);
        buf[..count].copy_from_slice(&self.frame[self.taken..self.taken + count]);
        self.taken += count;
        self.position += count as u64;
        Ok(count)
    }

    fn next_frame(&mut self, source: &mut dyn ReadSeek) -> Result<()> {
        self.frame.clear();
        self.taken = 0;
        let name = self.codec.name();

        match &mut self.codec {
            Codec::Stored => {
                if let Some(uncompressed) = self.blocks.read(source, &mut self.frame)?
                    && self.frame.len() != uncompressed
                {
                    return Err(damaged("a stored data block has the wrong size"));
                }
            }
            Codec::MsZip {
                inflater,
                window,
                payload,
            } => {
                let Some(uncompressed) = self.blocks.read(source, payload)? else {
                    return Ok(());
                };
                let body = payload
                    .strip_prefix(MSZIP_SIGNATURE)
                    .ok_or_else(|| damaged("an MSZIP data block lacks its signature"))?;
                if window.len() > FRAME {
                    window.drain(..window.len() - FRAME);
                }
                let start = window.len();
                inflater
                    .inflate_continuing(body, window, uncompressed)
                    .map_err(|error| {
                        damaged(&format!("an MSZIP data block is malformed: {error}"))
                    })?;
                if window.len() - start != uncompressed {
                    return Err(damaged("an MSZIP data block has the wrong size"));
                }
                self.frame.extend_from_slice(&window[start..]);
            }
            Codec::Lzx(_) | Codec::Quantum(_) => {
                let length =
                    usize::try_from((self.end - self.produced).min(FRAME as u64)).unwrap_or(FRAME);
                if length == 0 {
                    return Ok(());
                }
                let mut feed = Feed {
                    input: &mut self.input,
                    blocks: &mut self.blocks,
                    source,
                    failure: None,
                };
                let decoded = match &mut self.codec {
                    Codec::Lzx(lzx) => lzx.decode_frame(&mut feed, length, &mut self.frame),
                    Codec::Quantum(quantum) => {
                        quantum.decode_frame(&mut feed, length, &mut self.frame)
                    }
                    Codec::Stored | Codec::MsZip { .. } => Ok(()),
                };
                if let Some(error) = feed.failure.take() {
                    return Err(error);
                }
                if feed.is_overrun() {
                    return Err(damaged(&format!("{name} data ends early")));
                }
                if decoded.is_err() || self.frame.len() != length {
                    return Err(damaged(&format!("{name} data is malformed")));
                }
            }
        }

        self.produced += self.frame.len() as u64;
        Ok(())
    }
}

fn truncation(error: io::Error) -> Error {
    match error.kind() {
        io::ErrorKind::UnexpectedEof => damaged("a data block is truncated"),
        _ => Error::Io(error),
    }
}

fn damaged(reason: &str) -> Error {
    Error::Damaged(format!("cabinet is malformed: {reason}"))
}
