use super::Dialect;
use super::inline::{self, Setting};
use super::longest_backtick_run;
use super::phrasing::Phrasing;

pub(super) const LAST_NUMBER: u64 = 999_999_999;

#[derive(Debug)]
pub(super) enum Block {
    Paragraph(Phrasing),
    Heading(usize, Phrasing),
    Quote(Vec<Block>),
    List(List),
    Code(Code),
    Rule,
    Table(Vec<Vec<Phrasing>>),
}

#[derive(Debug)]
pub(super) struct Code {
    pub(super) language: Option<String>,
    pub(super) text: String,
}

#[derive(Debug)]
pub(super) struct List {
    pub(super) start: Option<u64>,
    pub(super) items: Vec<Vec<Block>>,
}

pub(super) fn render(blocks: &[Block], dialect: Dialect) -> String {
    match dialect {
        Dialect::Exact => exact(blocks),
        Dialect::Plain => plain(blocks, "\n\n"),
    }
}

fn plain(blocks: &[Block], separator: &str) -> String {
    let mut out = String::new();
    let mut previous = 0..0;
    for block in blocks {
        let kept = out.len();
        if kept > 0 {
            out.push_str(separator);
        }
        let start = out.len();
        block.render(&mut out, Dialect::Plain);
        if out.len() == start || out[previous.clone()] == out[start..] {
            out.truncate(kept);
        } else {
            previous = start..out.len();
        }
    }
    out
}

fn exact(blocks: &[Block]) -> String {
    let mut out = String::new();
    let mut alternate = false;
    let mut previous: Option<&Block> = None;
    for block in blocks {
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        match block {
            Block::List(list) => {
                let follows_like = matches!(previous, Some(Block::List(earlier)) if earlier.start.is_some() == list.start.is_some());
                alternate = follows_like && !alternate;
                list.write(&mut out, alternate, is_tight, exact);
            }
            other => other.render(&mut out, Dialect::Exact),
        }
        previous = Some(block);
    }
    out
}

impl Block {
    pub(super) fn into_paragraph(self) -> Option<Phrasing> {
        match self {
            Block::Paragraph(phrasing) => Some(phrasing),
            _ => None,
        }
    }

    fn render(&self, out: &mut String, dialect: Dialect) {
        match self {
            Block::Paragraph(phrasing) => {
                inline::render(out, phrasing, Setting::Paragraph, dialect);
            }
            Block::Heading(level, phrasing) => {
                out.extend(std::iter::repeat_n('#', *level));
                out.push(' ');
                inline::render(out, phrasing, Setting::Heading, dialect);
            }
            Block::Quote(blocks) => prefixed(out, "> ", "> ", &render(blocks, dialect)),
            Block::List(list) => match dialect {
                Dialect::Exact => list.write(out, false, is_tight, exact),
                Dialect::Plain => list.write(out, false, is_compact, item),
            },
            Block::Code(code) => {
                let fence = "`".repeat(longest_backtick_run(&code.text).max(2) + 1);
                out.push_str(&fence);
                out.push_str(code.language.as_deref().unwrap_or_default());
                out.push('\n');
                out.push_str(&code.text);
                out.push('\n');
                out.push_str(&fence);
            }
            Block::Rule => match dialect {
                Dialect::Exact => out.push_str("***"),
                Dialect::Plain => {}
            },
            Block::Table(rows) => table(out, rows, dialect),
        }
    }
}

impl List {
    pub(super) fn write(
        &self,
        out: &mut String,
        alternate: bool,
        is_tight: impl Fn(&[Block]) -> bool,
        content: impl Fn(&[Block]) -> String,
    ) {
        let tight = self.items.iter().all(|item| is_tight(item));
        let mut number = self.start;
        for (index, item) in self.items.iter().enumerate() {
            if index > 0 {
                out.push_str(if tight { "\n" } else { "\n\n" });
            }
            let marker = match (&mut number, alternate) {
                (Some(number), _) => {
                    let marker = format!("{number}{} ", if alternate { ')' } else { '.' });
                    *number = (*number + 1).min(LAST_NUMBER);
                    marker
                }
                (None, false) => "- ".to_owned(),
                (None, true) => "* ".to_owned(),
            };
            prefixed(out, &marker, &" ".repeat(marker.len()), &content(item));
        }
    }
}

pub(super) fn is_tight(item: &[Block]) -> bool {
    matches!(item, [Block::Paragraph(_)])
}

fn is_compact(item: &[Block]) -> bool {
    is_tight(item) || is_nested(item)
}

fn is_nested(item: &[Block]) -> bool {
    matches!(item, [Block::Paragraph(_), Block::List(_)])
}

fn item(blocks: &[Block]) -> String {
    match is_nested(blocks) {
        true => plain(blocks, "\n"),
        false => plain(blocks, "\n\n"),
    }
}

pub(super) fn prefixed(out: &mut String, first: &str, rest: &str, content: &str) {
    for (index, line) in content.split('\n').enumerate() {
        if index > 0 {
            out.push('\n');
        }
        let prefix = if index == 0 { first } else { rest };
        if line.is_empty() {
            out.push_str(prefix.trim_end());
        } else {
            out.push_str(prefix);
            out.push_str(line);
        }
    }
}

fn table(out: &mut String, rows: &[Vec<Phrasing>], dialect: Dialect) {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    for (index, row) in rows.iter().enumerate() {
        if index > 0 {
            out.push('\n');
        }
        out.push('|');
        for column in 0..columns {
            out.push(' ');
            if let Some(cell) = row.get(column) {
                inline::render(out, cell, Setting::Cell, dialect);
            }
            out.push_str(" |");
        }
        if index == 0 {
            out.push_str("\n|");
            out.push_str(&" --- |".repeat(columns));
        }
    }
}
