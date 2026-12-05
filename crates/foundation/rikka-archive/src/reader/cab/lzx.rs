use crate::reader::cab::folder::{FRAME, Feed, Malformed};

const MIN_MATCH: usize = 2;
const LITERALS: usize = 256;
const PRETREE_SYMBOLS: usize = 20;
const ALIGNED_SYMBOLS: usize = 8;
const PRIMARY_LENGTHS: usize = 7;
const LENGTH_SYMBOLS: usize = 249;
const MAX_POSITION_SLOTS: usize = 50;
const MAIN_SYMBOLS: usize = LITERALS + MAX_POSITION_SLOTS * 8;
const LENGTH_SLACK: usize = 64;
const MAX_CODE_LENGTH: usize = 16;
const TABLE_BITS: u32 = 10;
const FIRST_WINDOW_BITS: u8 = 15;
const POSITION_SLOTS: [usize; 7] = [30, 32, 34, 36, 38, 42, 50];
const TRANSLATION_FRAMES: u32 = 32_768;
const TRANSLATION_TAIL: usize = 10;
const CALL_OPCODE: u8 = 0xE8;
const REPEATED_OFFSETS_LEN: usize = 12;

const EXTRA_BITS: [u32; MAX_POSITION_SLOTS] = {
    let mut extra = [0; MAX_POSITION_SLOTS];
    let mut slot = 4;
    while slot < MAX_POSITION_SLOTS {
        let bits = (slot as u32 - 2) / 2;
        extra[slot] = if bits > 17 { 17 } else { bits };
        slot += 1;
    }
    extra
};

const POSITION_BASE: [u32; MAX_POSITION_SLOTS] = {
    let mut base = [0; MAX_POSITION_SLOTS];
    let mut slot = 1;
    while slot < MAX_POSITION_SLOTS {
        base[slot] = base[slot - 1] + (1 << EXTRA_BITS[slot - 1]);
        slot += 1;
    }
    base
};

#[derive(Default)]
struct Bits {
    buffer: u64,
    count: u32,
}

impl Bits {
    fn ensure(&mut self, feed: &mut Feed<'_>, wanted: u32) {
        while self.count < wanted {
            let low = feed.byte();
            let high = feed.byte();
            self.buffer |= u64::from(u16::from_le_bytes([low, high])) << (48 - self.count);
            self.count += 16;
        }
    }

    fn peek(&self, count: u32) -> u32 {
        (self.buffer >> (64 - count)) as u32
    }

    fn consume(&mut self, count: u32) {
        self.buffer <<= count;
        self.count -= count;
    }

    fn read(&mut self, feed: &mut Feed<'_>, count: u32) -> u32 {
        if count == 0 {
            return 0;
        }
        self.ensure(feed, count);
        let value = self.peek(count);
        self.consume(count);
        value
    }
}

#[derive(Default)]
struct Huffman {
    table: Vec<u16>,
    counts: [u16; MAX_CODE_LENGTH + 1],
    sorted: Vec<u16>,
}

impl Huffman {
    fn build(&mut self, lengths: &[u8]) -> Result<(), Malformed> {
        let mut counts = [0u16; MAX_CODE_LENGTH + 1];
        for &length in lengths {
            *counts.get_mut(usize::from(length)).ok_or(Malformed)? += 1;
        }
        counts[0] = 0;

        let mut left = 1i32;
        for &count in &counts[1..] {
            left = 2 * left - i32::from(count);
            if left < 0 {
                return Err(Malformed);
            }
        }
        self.table.clear();
        self.table.resize(1 << TABLE_BITS, 0);
        self.sorted.clear();
        self.counts = [0; MAX_CODE_LENGTH + 1];
        if left != 0 {
            return match counts.iter().all(|&count| count == 0) {
                true => Ok(()),
                false => Err(Malformed),
            };
        }
        self.counts = counts;

        let mut next = [0u32; MAX_CODE_LENGTH + 2];
        for length in 1..=MAX_CODE_LENGTH {
            next[length + 1] = (next[length] + u32::from(counts[length])) << 1;
        }
        let mut offsets = [0usize; MAX_CODE_LENGTH + 2];
        for length in 1..=MAX_CODE_LENGTH {
            offsets[length + 1] = offsets[length] + usize::from(counts[length]);
        }
        self.sorted.resize(offsets[MAX_CODE_LENGTH + 1], 0);

        for (symbol, &length) in lengths.iter().enumerate() {
            let length = usize::from(length);
            if length == 0 {
                continue;
            }
            self.sorted[offsets[length]] = symbol as u16;
            offsets[length] += 1;
            let code = next[length];
            next[length] += 1;
            if length <= TABLE_BITS as usize {
                let shift = TABLE_BITS as usize - length;
                let entry = (symbol as u16) << 5 | length as u16;
                let first = (code as usize) << shift;
                self.table[first..first + (1 << shift)].fill(entry);
            }
        }
        Ok(())
    }

    fn decode(&self, bits: &mut Bits, feed: &mut Feed<'_>) -> Result<u16, Malformed> {
        bits.ensure(feed, MAX_CODE_LENGTH as u32);
        let window = bits.peek(MAX_CODE_LENGTH as u32);
        let entry = self.table[(window >> (MAX_CODE_LENGTH as u32 - TABLE_BITS)) as usize];
        if entry != 0 {
            bits.consume(u32::from(entry & 31));
            return Ok(entry >> 5);
        }

        let mut code = 0u32;
        let mut first = 0u32;
        let mut index = 0usize;
        for length in 1..=MAX_CODE_LENGTH {
            code |= (window >> (MAX_CODE_LENGTH - length)) & 1;
            let count = u32::from(self.counts[length]);
            if code < first + count {
                bits.consume(length as u32);
                return Ok(self.sorted[index + (code - first) as usize]);
            }
            index += count as usize;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err(Malformed)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Block {
    Verbatim,
    Aligned,
    Uncompressed,
}

pub(crate) struct Lzx {
    window: Vec<u8>,
    position: usize,
    written: u64,
    slots: usize,
    repeats: [u32; 3],
    main_lengths: [u8; MAIN_SYMBOLS + LENGTH_SLACK],
    length_lengths: [u8; LENGTH_SYMBOLS + LENGTH_SLACK],
    pretree: Huffman,
    main: Huffman,
    length: Huffman,
    aligned: Huffman,
    block: Option<Block>,
    block_length: usize,
    block_remaining: usize,
    header_read: bool,
    translation_size: i32,
    translating: bool,
    frames: u32,
    bits: Bits,
}

impl Lzx {
    pub(crate) fn new(window_bits: u8) -> Lzx {
        Lzx {
            window: vec![0; 1 << window_bits],
            position: 0,
            written: 0,
            slots: POSITION_SLOTS[usize::from(window_bits - FIRST_WINDOW_BITS)],
            repeats: [1; 3],
            main_lengths: [0; MAIN_SYMBOLS + LENGTH_SLACK],
            length_lengths: [0; LENGTH_SYMBOLS + LENGTH_SLACK],
            pretree: Huffman::default(),
            main: Huffman::default(),
            length: Huffman::default(),
            aligned: Huffman::default(),
            block: None,
            block_length: 0,
            block_remaining: 0,
            header_read: false,
            translation_size: 0,
            translating: false,
            frames: 0,
            bits: Bits::default(),
        }
    }

    pub(crate) fn decode_frame(
        &mut self,
        feed: &mut Feed<'_>,
        length: usize,
        frame: &mut Vec<u8>,
    ) -> Result<(), Malformed> {
        if !self.header_read {
            self.translation_size = match self.bits.read(feed, 1) {
                1 => (self.bits.read(feed, 16) << 16 | self.bits.read(feed, 16)) as i32,
                _ => 0,
            };
            self.header_read = true;
        }

        let start = self.position;
        let mut todo = length;
        while todo > 0 {
            while self.block_remaining == 0 {
                if feed.is_overrun() {
                    return Err(Malformed);
                }
                self.read_block_header(feed)?;
            }
            let run = self.block_remaining.min(todo);
            todo -= run;
            self.block_remaining -= run;
            match self.block {
                Some(Block::Uncompressed) => {
                    for _ in 0..run {
                        self.put(feed.byte());
                    }
                }
                Some(block) => self.decode_run(feed, run, block == Block::Aligned)?,
                None => return Err(Malformed),
            }
        }

        if self.bits.count > 0 {
            self.bits.ensure(feed, 16);
        }
        let partial = self.bits.count & 15;
        self.bits.consume(partial);

        frame.extend_from_slice(&self.window[start..start + length]);
        if self.position == self.window.len() {
            self.position = 0;
        }
        if self.translating
            && self.translation_size != 0
            && length > TRANSLATION_TAIL
            && self.frames < TRANSLATION_FRAMES
        {
            translate(
                frame,
                self.frames as i32 * FRAME as i32,
                self.translation_size,
            );
        }
        self.frames += 1;
        Ok(())
    }

    fn read_block_header(&mut self, feed: &mut Feed<'_>) -> Result<(), Malformed> {
        if self.block == Some(Block::Uncompressed) {
            if self.block_length & 1 == 1 {
                feed.byte();
            }
            self.bits = Bits::default();
        }

        let kind = self.bits.read(feed, 3);
        let high = self.bits.read(feed, 16);
        let low = self.bits.read(feed, 8);
        self.block_length = (high << 8 | low) as usize;
        self.block_remaining = self.block_length;

        self.block = Some(match kind {
            1 => {
                self.read_trees(feed)?;
                Block::Verbatim
            }
            2 => {
                let mut lengths = [0u8; ALIGNED_SYMBOLS];
                for length in &mut lengths {
                    *length = self.bits.read(feed, 3) as u8;
                }
                self.aligned.build(&lengths)?;
                self.read_trees(feed)?;
                Block::Aligned
            }
            3 => {
                self.translating = true;
                if self.bits.count == 0 {
                    self.bits.ensure(feed, 16);
                }
                self.bits = Bits::default();
                let mut stored = [0u8; REPEATED_OFFSETS_LEN];
                for byte in &mut stored {
                    *byte = feed.byte();
                }
                for (repeat, &bytes) in self.repeats.iter_mut().zip(stored.as_chunks::<4>().0) {
                    *repeat = u32::from_le_bytes(bytes);
                }
                Block::Uncompressed
            }
            _ => return Err(Malformed),
        });
        Ok(())
    }

    fn read_trees(&mut self, feed: &mut Feed<'_>) -> Result<(), Malformed> {
        let main_symbols = LITERALS + self.slots * 8;
        self.read_lengths(feed, Tree::Main, 0, LITERALS)?;
        self.read_lengths(feed, Tree::Main, LITERALS, main_symbols)?;
        self.main.build(&self.main_lengths[..main_symbols])?;
        if self.main_lengths[usize::from(CALL_OPCODE)] != 0 {
            self.translating = true;
        }
        self.read_lengths(feed, Tree::Length, 0, LENGTH_SYMBOLS)?;
        self.length.build(&self.length_lengths[..LENGTH_SYMBOLS])
    }

    fn read_lengths(
        &mut self,
        feed: &mut Feed<'_>,
        tree: Tree,
        first: usize,
        last: usize,
    ) -> Result<(), Malformed> {
        let mut pretree_lengths = [0u8; PRETREE_SYMBOLS];
        for length in &mut pretree_lengths {
            *length = self.bits.read(feed, 4) as u8;
        }
        self.pretree.build(&pretree_lengths)?;

        let Lzx {
            bits,
            pretree,
            main_lengths,
            length_lengths,
            ..
        } = self;
        let lengths: &mut [u8] = match tree {
            Tree::Main => main_lengths,
            Tree::Length => length_lengths,
        };
        let delta = |previous: u8, symbol: u16| -> Result<u8, Malformed> {
            match symbol {
                0..=16 => Ok(((u16::from(previous) + 17 - symbol) % 17) as u8),
                _ => Err(Malformed),
            }
        };

        let mut at = first;
        while at < last {
            let symbol = pretree.decode(bits, feed)?;
            let (value, run) = match symbol {
                17 => (0, 4 + bits.read(feed, 4) as usize),
                18 => (0, 20 + bits.read(feed, 5) as usize),
                19 => {
                    let run = 4 + bits.read(feed, 1) as usize;
                    let symbol = pretree.decode(bits, feed)?;
                    (delta(lengths[at], symbol)?, run)
                }
                _ => (delta(lengths[at], symbol)?, 1),
            };
            lengths.get_mut(at..at + run).ok_or(Malformed)?.fill(value);
            at += run;
            if feed.is_overrun() {
                return Err(Malformed);
            }
        }
        Ok(())
    }

    fn decode_run(
        &mut self,
        feed: &mut Feed<'_>,
        mut run: usize,
        aligned: bool,
    ) -> Result<(), Malformed> {
        while run > 0 {
            let symbol = usize::from(self.main.decode(&mut self.bits, feed)?);
            if symbol < LITERALS {
                self.put(symbol as u8);
                run -= 1;
                continue;
            }

            let symbol = symbol - LITERALS;
            let mut length = symbol & 7;
            if length == PRIMARY_LENGTHS {
                length += usize::from(self.length.decode(&mut self.bits, feed)?);
            }
            length += MIN_MATCH;

            let offset = match symbol >> 3 {
                0 => self.repeats[0],
                1 => {
                    self.repeats.swap(0, 1);
                    self.repeats[0]
                }
                2 => {
                    self.repeats.swap(0, 2);
                    self.repeats[0]
                }
                slot => {
                    let extra = EXTRA_BITS[slot];
                    let mut offset = POSITION_BASE[slot] - 2;
                    if aligned && extra >= 3 {
                        offset += self.bits.read(feed, extra - 3) << 3;
                        offset += u32::from(self.aligned.decode(&mut self.bits, feed)?);
                    } else {
                        offset += self.bits.read(feed, extra);
                    }
                    self.repeats = [offset, self.repeats[0], self.repeats[1]];
                    offset
                }
            };

            if length > run {
                return Err(Malformed);
            }
            self.copy(offset as usize, length)?;
            run -= length;
        }
        Ok(())
    }

    fn put(&mut self, byte: u8) {
        self.window[self.position] = byte;
        self.position += 1;
        self.written += 1;
    }

    fn copy(&mut self, offset: usize, length: usize) -> Result<(), Malformed> {
        let size = self.window.len();
        if offset == 0 || offset > size || offset as u64 > self.written {
            return Err(Malformed);
        }
        let mut from = (self.position + size - offset) % size;
        for _ in 0..length {
            let byte = self.window[from];
            self.put(byte);
            from = (from + 1) % size;
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum Tree {
    Main,
    Length,
}

fn translate(frame: &mut [u8], start: i32, size: i32) {
    let end = frame.len() - TRANSLATION_TAIL;
    let mut at = 0;
    let mut position = start;
    while at < end {
        if frame[at] != CALL_OPCODE {
            at += 1;
            position += 1;
            continue;
        }
        let operand = &mut frame[at + 1..at + 5];
        let absolute = i32::from_le_bytes([operand[0], operand[1], operand[2], operand[3]]);
        if absolute >= -position && absolute < size {
            let relative = match absolute >= 0 {
                true => absolute - position,
                false => absolute.wrapping_add(size),
            };
            operand.copy_from_slice(&relative.to_le_bytes());
        }
        at += 5;
        position += 5;
    }
}
