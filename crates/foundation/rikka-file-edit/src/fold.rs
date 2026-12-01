use std::ops::Range;

use crate::text::starts_line;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tier {
    Exact,
    TrailingWhitespace,
    Indentation,
    Punctuation,
}

impl Tier {
    pub(crate) const ALL: [Tier; 4] = [
        Tier::Exact,
        Tier::TrailingWhitespace,
        Tier::Indentation,
        Tier::Punctuation,
    ];

    pub(crate) fn describe(self) -> Option<&'static str> {
        match self {
            Tier::Exact => None,
            Tier::TrailingWhitespace => Some("ignoring trailing whitespace"),
            Tier::Indentation => Some("ignoring indentation"),
            Tier::Punctuation => {
                Some("taking typographic quotes, dashes and spaces as their ASCII forms")
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Kept {
    folded: usize,
    original: usize,
    newline: usize,
}

#[derive(Debug)]
pub(crate) struct Folded {
    tier: Tier,
    text: String,
    lines: Vec<Kept>,
    trimmed_end: bool,
}

impl Folded {
    pub(crate) fn new(source: &str, tier: Tier) -> Folded {
        let mut text = String::with_capacity(source.len());
        let mut kept_lines = Vec::new();
        let mut trimmed_end = false;
        let mut start = 0;
        let mut lines = source.split('\n').peekable();

        while let Some(line) = lines.next() {
            let kept_start = match tier {
                Tier::Indentation => line.len() - line.trim_start().len(),
                _ => 0,
            };
            let kept = line[kept_start..].trim_end();
            let last = lines.peek().is_none();
            trimmed_end = last && kept_start + kept.len() < line.len();

            kept_lines.push(Kept {
                folded: text.len(),
                original: start + kept_start,
                newline: start + line.len(),
            });
            match tier {
                Tier::Punctuation => text.extend(kept.chars().map(ascii_form)),
                _ => text.push_str(kept),
            }
            if !last {
                text.push('\n');
            }
            start += line.len() + 1;
        }

        Folded {
            tier,
            text,
            lines: kept_lines,
            trimmed_end,
        }
    }

    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    pub(crate) fn trimmed_end(&self) -> bool {
        self.trimmed_end
    }

    pub(crate) fn starts_line(&self, at: usize) -> bool {
        starts_line(&self.text, at)
    }

    pub(crate) fn ends_line(&self, end: usize) -> bool {
        let bytes = self.text.as_bytes();
        end == bytes.len() || bytes[end] == b'\n' || (end > 0 && bytes[end - 1] == b'\n')
    }

    pub(crate) fn origin(&self, source: &str, folded: Range<usize>) -> Range<usize> {
        let mut start = self.original(source, folded.start);
        if self.starts_line(folded.start) {
            start = source[..start].rfind('\n').map_or(0, |at| at + 1);
        }
        let last = self.original(source, folded.end - 1);
        let mut end = last + source[last..].chars().next().map_or(0, char::len_utf8);
        if self.text.as_bytes()[folded.end - 1] != b'\n' && self.ends_line(folded.end) {
            end = source[end..].find('\n').map_or(source.len(), |at| end + at);
        }
        start..end
    }

    fn original(&self, source: &str, at: usize) -> usize {
        let line = self.lines[self.lines.partition_point(|kept| kept.folded <= at) - 1];
        if self.text.as_bytes()[at] == b'\n' {
            return line.newline;
        }
        match self.tier {
            Tier::Punctuation => {
                let nth = self.text[line.folded..at].chars().count();
                line.original
                    + source[line.original..]
                        .char_indices()
                        .nth(nth)
                        .map_or(0, |(offset, _)| offset)
            }
            _ => line.original + at - line.folded,
        }
    }
}

fn ascii_form(character: char) -> char {
    match character {
        '\u{2018}' | '\u{2019}' | '\u{201a}' | '\u{201b}' | '\u{2032}' => '\'',
        '\u{201c}' | '\u{201d}' | '\u{201e}' | '\u{201f}' | '\u{2033}' => '"',
        '\u{2010}'..='\u{2015}' | '\u{2212}' => '-',
        '\u{00a0}' | '\u{2002}'..='\u{200a}' | '\u{202f}' | '\u{205f}' | '\u{3000}' => ' ',
        other => other,
    }
}
