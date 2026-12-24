mod block;
mod css;
mod formula;
mod inline;
mod phrasing;
mod reading;
mod table;
mod text;
mod tidy;
mod walk;

use crate::article::Cleaned;
use crate::document::Document;

use block::Block;
use reading::Reading;

pub(crate) use css::conceals;
pub(crate) use walk::is_skipped;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dialect {
    Exact,
    Plain,
}

impl Document<'_> {
    #[must_use]
    pub fn to_markdown(&self) -> String {
        block::render(&walk::blocks(self, Reading::default()), Dialect::Exact)
    }

    #[must_use]
    pub fn to_text(&self) -> String {
        text::render(&walk::blocks(self, Reading::default()))
    }
}

pub(crate) fn article(
    document: &Document<'_>,
    cleaned: &Cleaned<'_>,
    title: Option<&str>,
) -> String {
    let reading = Reading::article(cleaned);
    let blocks = match cleaned.root {
        Some(root) => walk::contents(root, &phrasing::Style::default(), reading),
        None => walk::blocks(document, reading),
    };
    let blocks = tidy::without_empty_sections(blocks);
    let markdown = block::render(&blocks, Dialect::Plain);
    let is_titled = blocks
        .iter()
        .any(|block| matches!(block, Block::Heading(1, _)));
    match title.filter(|_| !is_titled && !markdown.is_empty()) {
        Some(title) => format!("# {title}\n\n{markdown}"),
        None => markdown,
    }
}

fn longest_backtick_run(text: &str) -> usize {
    text.split(|character| character != '`')
        .map(str::len)
        .max()
        .unwrap_or(0)
}
