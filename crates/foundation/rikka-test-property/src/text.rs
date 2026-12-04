use crate::random::SplitMix;

struct Block {
    weight: u32,
    first: char,
    last: char,
}

const fn block(weight: u32, first: char, last: char) -> Block {
    Block {
        weight,
        first,
        last,
    }
}

const BLOCKS: [Block; 20] = [
    block(40, 'a', 'z'),
    block(12, ' ', '~'),
    block(4, '\0', '\u{1f}'),
    block(1, '\u{7f}', '\u{9f}'),
    block(4, '\u{a0}', '\u{ff}'),
    block(4, '\u{300}', '\u{36f}'),
    block(3, '\u{590}', '\u{6ff}'),
    block(2, '\u{900}', '\u{97f}'),
    block(4, '\u{4e00}', '\u{9fff}'),
    block(2, '\u{ac00}', '\u{d7a3}'),
    block(4, '\u{1f300}', '\u{1faff}'),
    block(2, '\u{200b}', '\u{200f}'),
    block(1, '\u{2028}', '\u{202e}'),
    block(1, '\u{d7ff}', '\u{d7ff}'),
    block(1, '\u{e000}', '\u{e000}'),
    block(1, '\u{fe0e}', '\u{fe0f}'),
    block(1, '\u{feff}', '\u{feff}'),
    block(1, '\u{fffd}', '\u{ffff}'),
    block(1, '\u{10000}', '\u{10000}'),
    block(1, '\u{10ffff}', '\u{10ffff}'),
];

fn size(block: &Block) -> u64 {
    u64::from(block.last) - u64::from(block.first) + 1
}

pub(crate) fn alphabet_len() -> u64 {
    BLOCKS.iter().map(size).sum()
}

pub(crate) fn char_at(mut index: u64) -> char {
    for block in &BLOCKS {
        if index < size(block) {
            return char::from_u32(u32::from(block.first) + index as u32)
                .expect("alphabet blocks hold scalar values");
        }
        index -= size(block);
    }
    BLOCKS[0].first
}

pub(crate) fn random_index(random: &mut SplitMix) -> u64 {
    let total: u64 = BLOCKS.iter().map(|block| u64::from(block.weight)).sum();
    let mut ticket = random.upto(total - 1);
    let mut offset = 0;
    for block in &BLOCKS {
        if ticket < u64::from(block.weight) {
            return offset + random.upto(size(block) - 1);
        }
        ticket -= u64::from(block.weight);
        offset += size(block);
    }
    0
}
