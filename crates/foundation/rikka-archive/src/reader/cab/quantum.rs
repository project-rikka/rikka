use crate::reader::cab::folder::{FRAME, Feed, Malformed};

const SELECTOR: usize = 0;
const FIRST_LITERAL: usize = 1;
const SHORT_POSITION: usize = 5;
const MIDDLE_POSITION: usize = 6;
const LONG_POSITION: usize = 7;
const LONG_LENGTH: usize = 8;
const MODELS: usize = 9;
const LITERALS_PER_MODEL: u16 = 64;
const SELECTORS: usize = 7;
const LENGTH_SLOTS: usize = 27;
const SHORT_POSITION_SLOTS: usize = 24;
const MIDDLE_POSITION_SLOTS: usize = 36;
const FIRST_SHIFTS: u32 = 4;
const LATER_SHIFTS: u32 = 50;
const FREQUENCY_STEP: u16 = 8;
const FREQUENCY_LIMIT: u16 = 3800;
const FRAME_TRAILER: u32 = 0xFF;

const POSITION_BASE: [u32; 42] = [
    0, 1, 2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 64, 96, 128, 192, 256, 384, 512, 768, 1024, 1536,
    2048, 3072, 4096, 6144, 8192, 12288, 16384, 24576, 32768, 49152, 65536, 98304, 131072, 196608,
    262144, 393216, 524288, 786432, 1048576, 1572864,
];
const POSITION_EXTRA: [u32; 42] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13, 14, 14, 15, 15, 16, 16, 17, 17, 18, 18, 19, 19,
];
const LENGTH_BASE: [u32; LENGTH_SLOTS] = [
    0, 1, 2, 3, 4, 5, 6, 8, 10, 12, 14, 18, 22, 26, 30, 38, 46, 54, 62, 78, 94, 110, 126, 158, 190,
    222, 254,
];
const LENGTH_EXTRA: [u32; LENGTH_SLOTS] = [
    0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];

#[derive(Clone, Copy)]
struct Entry {
    symbol: u16,
    cumulative: u16,
}

struct Model {
    shifts_left: u32,
    entries: Vec<Entry>,
}

impl Model {
    fn new(first: u16, len: usize) -> Model {
        Model {
            shifts_left: FIRST_SHIFTS,
            entries: (0..=len)
                .map(|index| Entry {
                    symbol: first + index as u16,
                    cumulative: (len - index) as u16,
                })
                .collect(),
        }
    }

    fn len(&self) -> usize {
        self.entries.len() - 1
    }

    fn update(&mut self) {
        let len = self.len();
        let entries = &mut self.entries;
        self.shifts_left -= 1;
        if self.shifts_left > 0 {
            for index in (0..len).rev() {
                entries[index].cumulative >>= 1;
                if entries[index].cumulative <= entries[index + 1].cumulative {
                    entries[index].cumulative = entries[index + 1].cumulative + 1;
                }
            }
            return;
        }

        self.shifts_left = LATER_SHIFTS;
        for index in 0..len {
            let frequency = entries[index].cumulative - entries[index + 1].cumulative + 1;
            entries[index].cumulative = frequency >> 1;
        }
        for first in 0..len.saturating_sub(1) {
            for second in first + 1..len {
                if entries[first].cumulative < entries[second].cumulative {
                    entries.swap(first, second);
                }
            }
        }
        for index in (0..len).rev() {
            entries[index].cumulative += entries[index + 1].cumulative;
        }
    }
}

#[derive(Default)]
struct Bits {
    buffer: u64,
    count: u32,
}

impl Bits {
    fn read(&mut self, feed: &mut Feed<'_>, count: u32) -> u32 {
        if count == 0 {
            return 0;
        }
        while self.count < count {
            self.buffer |= u64::from(feed.byte()) << (56 - self.count);
            self.count += 8;
        }
        let value = (self.buffer >> (64 - count)) as u32;
        self.buffer <<= count;
        self.count -= count;
        value
    }

    fn align_to_byte(&mut self) {
        let partial = self.count & 7;
        self.buffer <<= partial;
        self.count -= partial;
    }
}

pub(crate) struct Quantum {
    window: Vec<u8>,
    position: usize,
    written: u64,
    models: [Model; MODELS],
    low: u16,
    high: u16,
    code: u16,
    header_read: bool,
    bits: Bits,
}

impl Quantum {
    pub(crate) fn new(window_bits: u8) -> Quantum {
        let position_slots = usize::from(window_bits) * 2;
        Quantum {
            window: vec![0; 1 << window_bits],
            position: 0,
            written: 0,
            models: [
                Model::new(0, SELECTORS),
                Model::new(0, usize::from(LITERALS_PER_MODEL)),
                Model::new(LITERALS_PER_MODEL, usize::from(LITERALS_PER_MODEL)),
                Model::new(2 * LITERALS_PER_MODEL, usize::from(LITERALS_PER_MODEL)),
                Model::new(3 * LITERALS_PER_MODEL, usize::from(LITERALS_PER_MODEL)),
                Model::new(0, position_slots.min(SHORT_POSITION_SLOTS)),
                Model::new(0, position_slots.min(MIDDLE_POSITION_SLOTS)),
                Model::new(0, position_slots),
                Model::new(0, LENGTH_SLOTS),
            ],
            low: 0,
            high: 0,
            code: 0,
            header_read: false,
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
            self.high = 0xFFFF;
            self.low = 0;
            self.code = self.bits.read(feed, 16) as u16;
            self.header_read = true;
        }

        let mut todo = length;
        while todo > 0 {
            let selector = usize::from(self.symbol(feed, SELECTOR));
            if selector < 4 {
                let byte = self.symbol(feed, FIRST_LITERAL + selector) as u8;
                self.put(byte, frame);
                todo -= 1;
                continue;
            }

            let (length, slot) = match selector {
                4 => (3, self.symbol(feed, SHORT_POSITION)),
                5 => (4, self.symbol(feed, MIDDLE_POSITION)),
                6 => {
                    let slot = usize::from(self.symbol(feed, LONG_LENGTH));
                    let extra = self.bits.read(feed, LENGTH_EXTRA[slot]);
                    let length = LENGTH_BASE[slot] + extra + 5;
                    (length as usize, self.symbol(feed, LONG_POSITION))
                }
                _ => return Err(Malformed),
            };
            let slot = usize::from(slot);
            let offset = POSITION_BASE[slot] + self.bits.read(feed, POSITION_EXTRA[slot]) + 1;

            if length > todo {
                return Err(Malformed);
            }
            self.copy(offset as usize, length, frame)?;
            todo -= length;
            if feed.is_overrun() {
                return Err(Malformed);
            }
        }

        if length == FRAME {
            self.bits.align_to_byte();
            while self.bits.read(feed, 8) != FRAME_TRAILER {
                if feed.is_overrun() {
                    return Err(Malformed);
                }
            }
            self.header_read = false;
        }
        Ok(())
    }

    fn symbol(&mut self, feed: &mut Feed<'_>, model: usize) -> u16 {
        let model = &mut self.models[model];
        let low = u32::from(self.low);
        let total = u32::from(model.entries[0].cumulative);
        let range = u32::from(self.high.wrapping_sub(self.low)) + 1;
        let target = (u32::from(self.code)
            .wrapping_sub(low)
            .wrapping_add(1)
            .wrapping_mul(total)
            .wrapping_sub(1)
            / range)
            & 0xFFFF;

        let mut index = 1;
        while index < model.len() && u32::from(model.entries[index].cumulative) > target {
            index += 1;
        }
        let symbol = model.entries[index - 1].symbol;

        let range = u32::from(self.high).wrapping_sub(low).wrapping_add(1);
        let upper = u32::from(model.entries[index - 1].cumulative).wrapping_mul(range) / total;
        let lower = u32::from(model.entries[index].cumulative).wrapping_mul(range) / total;
        self.high = low.wrapping_add(upper).wrapping_sub(1) as u16;
        self.low = low.wrapping_add(lower) as u16;

        for entry in &mut model.entries[..index] {
            entry.cumulative += FREQUENCY_STEP;
        }
        if model.entries[0].cumulative > FREQUENCY_LIMIT {
            model.update();
        }

        loop {
            if self.low & 0x8000 != self.high & 0x8000 {
                if self.low & 0x4000 != 0 && self.high & 0x4000 == 0 {
                    self.code ^= 0x4000;
                    self.low &= 0x3FFF;
                    self.high |= 0x4000;
                } else {
                    break;
                }
            }
            self.low <<= 1;
            self.high = self.high << 1 | 1;
            self.code = self.code << 1 | self.bits.read(feed, 1) as u16;
        }
        symbol
    }

    fn put(&mut self, byte: u8, frame: &mut Vec<u8>) {
        self.window[self.position] = byte;
        self.position = (self.position + 1) % self.window.len();
        self.written += 1;
        frame.push(byte);
    }

    fn copy(&mut self, offset: usize, length: usize, frame: &mut Vec<u8>) -> Result<(), Malformed> {
        let size = self.window.len();
        if offset > size || offset as u64 > self.written {
            return Err(Malformed);
        }
        let mut from = (self.position + size - offset) % size;
        for _ in 0..length {
            let byte = self.window[from];
            self.put(byte, frame);
            from = (from + 1) % size;
        }
        Ok(())
    }
}
