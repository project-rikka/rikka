use std::ops::Range;

const ESCAPE: char = '\u{1b}';
const FOREGROUND: u32 = 30;
const BACKGROUND: u32 = 40;
const BRIGHT: u8 = 8;
const GREY: u8 = BRIGHT;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Painted {
    pub text: String,
    pub runs: Vec<Run>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub range: Range<usize>,
    pub style: Style,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub foreground: Option<u8>,
    pub background: Option<u8>,
    pub bold: bool,
    pub underline: bool,
}

impl Style {
    fn is_plain(self) -> bool {
        self == Style::default()
    }

    fn apply(&mut self, code: u32) {
        match code {
            0 => *self = Style::default(),
            1 => self.bold = true,
            4 => self.underline = true,
            22 => self.bold = false,
            24 => self.underline = false,
            30 => self.foreground = Some(GREY),
            31..=37 => self.foreground = Some((code - FOREGROUND) as u8),
            39 => self.foreground = None,
            40..=47 => self.background = Some((code - BACKGROUND) as u8 + BRIGHT),
            49 => self.background = None,
            _ => {}
        }
    }
}

#[must_use]
pub fn paint(source: &str) -> Painted {
    let mut painted = Painted::default();
    let mut style = Style::default();
    let mut start = 0;
    let mut chars = source.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != ESCAPE {
            painted.text.push(ch);
            continue;
        }
        if chars.peek() != Some(&'[') {
            continue;
        }
        chars.next();
        let mut parameters = String::new();
        let mut last = None;
        for next in chars.by_ref() {
            if next.is_ascii_digit() || next == ';' {
                parameters.push(next);
            } else {
                last = Some(next);
                break;
            }
        }
        if last != Some('m') {
            continue;
        }
        let mut next = style;
        for code in parameters.split(';') {
            next.apply(code.parse().unwrap_or(0));
        }
        if next != style {
            close(&mut painted, start, style);
            start = painted.text.len();
            style = next;
        }
    }
    close(&mut painted, start, style);
    painted
}

fn close(painted: &mut Painted, start: usize, style: Style) {
    let end = painted.text.len();
    if start < end && !style.is_plain() {
        painted.runs.push(Run {
            range: start..end,
            style,
        });
    }
}
