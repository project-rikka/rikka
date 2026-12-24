use super::block::Block;

const MOST_EMPTY_SHARE: usize = 3;

pub(super) fn without_empty_sections(blocks: Vec<Block>) -> Vec<Block> {
    let headings = blocks
        .iter()
        .filter(|block| matches!(block, Block::Heading(..)))
        .count();
    let empty: Vec<bool> = blocks
        .iter()
        .enumerate()
        .map(|(index, block)| is_empty_section(block, blocks.get(index + 1)))
        .collect();
    if empty.iter().filter(|empty| **empty).count() * MOST_EMPTY_SHARE > headings {
        return blocks;
    }
    blocks
        .into_iter()
        .zip(empty)
        .filter(|(_, empty)| !empty)
        .map(|(block, _)| block)
        .collect()
}

fn is_empty_section(block: &Block, next: Option<&Block>) -> bool {
    let Block::Heading(level, phrasing) = block else {
        return false;
    };
    *level > 1
        && !phrasing.has_links()
        && match next {
            Some(Block::Heading(following, _)) => following <= level,
            Some(_) => false,
            None => true,
        }
}
