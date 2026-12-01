use std::ops::Range;

use crate::text::starts_line;

#[derive(Debug)]
pub(crate) struct Body<'a> {
    lines: &'a [&'a str],
    text: String,
    starts: Vec<usize>,
}

impl<'a> Body<'a> {
    pub(crate) fn new(lines: &'a [&'a str], newline: bool) -> Body<'a> {
        let mut text = String::with_capacity(lines.iter().map(|line| line.len() + 1).sum());
        let mut starts = Vec::with_capacity(lines.len());
        for (index, line) in lines.iter().enumerate() {
            starts.push(text.len());
            text.push_str(line);
            if newline || index + 1 < lines.len() {
                text.push('\n');
            }
        }
        Body {
            lines,
            text,
            starts,
        }
    }

    pub(crate) fn lines(&self) -> &'a [&'a str] {
        self.lines
    }

    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    pub(crate) fn line_of(&self, at: usize) -> usize {
        self.starts
            .partition_point(|&start| start <= at)
            .saturating_sub(1)
    }

    pub(crate) fn line_range(&self, span: &Range<usize>) -> Range<usize> {
        self.line_of(span.start)..self.line_of(span.end.saturating_sub(1).max(span.start)) + 1
    }

    pub(crate) fn starts_line(&self, at: usize) -> bool {
        starts_line(&self.text, at)
    }

    pub(crate) fn ends_line(&self, at: usize) -> bool {
        at == self.text.len() || self.text.as_bytes()[at] == b'\n'
    }
}
