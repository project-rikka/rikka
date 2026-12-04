use std::io::Write;
use std::os::unix::net::UnixStream;

use rikka_test_property::{Source, check};
use rikka_wayland_wire::{Connection, Fill, MAX_MESSAGE_SIZE, WireError};

const WORDS: [u32; 9] = [
    0,
    4 << 16,
    6 << 16,
    (8 << 16) | 7,
    12 << 16,
    (16 << 16) | 0xFFFF,
    4096 << 16,
    4100 << 16,
    u32::MAX,
];

const LONGEST: u32 = 5;

#[derive(Debug, PartialEq)]
enum Frame {
    Message {
        object: u32,
        opcode: u16,
        size: usize,
    },
    Incomplete,
    Bad(usize),
}

fn next_frame(bytes: &[u8]) -> Frame {
    let Some(header) = bytes.get(..8) else {
        return Frame::Incomplete;
    };
    let word = |at: usize| u32::from_ne_bytes(header[at..at + 4].try_into().unwrap());
    let size = (word(4) >> 16) as usize;
    if !(8..=MAX_MESSAGE_SIZE).contains(&size) || !size.is_multiple_of(4) {
        return Frame::Bad(size);
    }
    if bytes.len() < size {
        return Frame::Incomplete;
    }
    Frame::Message {
        object: word(0),
        opcode: word(4) as u16,
        size,
    }
}

struct Reader {
    feed: UnixStream,
    connection: Connection,
    stream: Vec<u8>,
    consumed: usize,
    broken: bool,
}

impl Reader {
    fn new() -> Reader {
        let (feed, inbox) = UnixStream::pair().unwrap();
        Reader {
            feed,
            connection: Connection::new(inbox),
            stream: Vec::new(),
            consumed: 0,
            broken: false,
        }
    }

    fn feed(&mut self, bytes: &[u8]) {
        if self.broken || bytes.is_empty() {
            return;
        }
        self.feed.write_all(bytes).unwrap();
        self.stream.extend_from_slice(bytes);
        loop {
            match self.connection.fill().unwrap() {
                Fill::Read(_) => {}
                Fill::WouldBlock => return,
                other => panic!("the reader should keep reading, got {other:?}"),
            }
            self.drain();
            if self.broken {
                return;
            }
        }
    }

    fn drain(&mut self) {
        loop {
            let rest = &self.stream[self.consumed..];
            match (self.connection.peek(), next_frame(rest)) {
                (Ok(None), Frame::Incomplete) => return,
                (Err(WireError::BadSize(size)), Frame::Bad(expected)) => {
                    assert_eq!(size, expected);
                    self.broken = true;
                    return;
                }
                (
                    Ok(Some(header)),
                    Frame::Message {
                        object,
                        opcode,
                        size,
                    },
                ) => {
                    assert_eq!(
                        (header.object, header.opcode, header.size),
                        (object, opcode, size)
                    );
                    let message = self.connection.message(header);
                    assert_eq!(message.body(), &rest[8..size]);
                    drop(message);
                    self.consumed += size;
                }
                (peeked, expected) => panic!("peek gave {peeked:?}, the stream holds {expected:?}"),
            }
        }
    }
}

#[test]
fn every_stream_of_up_to_five_size_words_frames_like_the_model() {
    for length in 0..=LONGEST {
        for mut index in 0..(WORDS.len() as u32).pow(length) {
            let mut reader = Reader::new();
            for _ in 0..length {
                let word = WORDS[(index % WORDS.len() as u32) as usize];
                index /= WORDS.len() as u32;
                reader.feed(&word.to_ne_bytes());
            }
        }
    }
}

fn segment(source: &mut Source) -> Vec<u8> {
    let mut bytes = Vec::new();
    match source.below(4) {
        0 | 1 => {
            let size = 8 + 4 * source.int(0..=16usize);
            bytes.extend_from_slice(&source.int::<u32>(..).to_ne_bytes());
            let word = ((size as u32) << 16) | u32::from(source.int::<u16>(..));
            bytes.extend_from_slice(&word.to_ne_bytes());
            bytes.extend(source.bytes(size - 8..=size - 8));
        }
        2 => {
            bytes.extend_from_slice(&source.int::<u32>(..).to_ne_bytes());
            bytes.extend_from_slice(&source.int::<u32>(..).to_ne_bytes());
        }
        _ => bytes.extend(source.bytes(0..=12)),
    }
    bytes
}

#[test]
fn arbitrary_bytes_in_any_chunking_frame_like_the_model() {
    check(
        |source| {
            let stream: Vec<u8> = source.vec(0..=10, segment).concat();
            let mut cuts = source.vec(0..=12, |source| source.int(0..=stream.len()));
            cuts.extend([0, stream.len()]);
            cuts.sort_unstable();
            (stream, cuts)
        },
        |(stream, cuts)| {
            let mut reader = Reader::new();
            for window in cuts.windows(2) {
                reader.feed(&stream[window[0]..window[1]]);
            }
        },
    );
}
