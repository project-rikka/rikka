use std::rc::Rc;

const INVISIBLE: [char; 6] = [
    '\u{200b}', '\u{200c}', '\u{034f}', '\u{feff}', '\u{00ad}', '\u{2060}',
];
const MOST_BREAKS: usize = 2;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Style {
    pub(super) strong: bool,
    pub(super) emphasis: bool,
    pub(super) strike: bool,
    pub(super) code: bool,
    pub(super) link: Option<Rc<str>>,
}

#[derive(Debug)]
pub(super) enum Piece {
    Text { text: String, style: Style },
    Break,
}

#[derive(Debug, Default)]
pub(super) struct Phrasing {
    pub(super) pieces: Vec<Piece>,
}

impl Phrasing {
    pub(super) fn has_breaks(&self) -> bool {
        self.pieces
            .iter()
            .any(|piece| matches!(piece, Piece::Break))
    }

    pub(super) fn has_links(&self) -> bool {
        self.pieces
            .iter()
            .any(|piece| matches!(piece, Piece::Text { style, .. } if style.link.is_some()))
    }

    pub(super) fn link_to(&mut self, target: &Rc<str>) {
        for piece in &mut self.pieces {
            if let Piece::Text { style, .. } = piece {
                style.link = Some(Rc::clone(target));
            }
        }
    }

    pub(super) fn with_whole_links_only(mut self) -> Phrasing {
        let mut links = self.pieces.iter().filter_map(|piece| match piece {
            Piece::Text { text, style } if !text.trim().is_empty() => Some(&style.link),
            Piece::Text { .. } | Piece::Break => None,
        });
        let first = links.next();
        if links.all(|link| Some(link) == first) {
            return self;
        }
        for piece in &mut self.pieces {
            if let Piece::Text { style, .. } = piece {
                style.link = None;
            }
        }
        self
    }

    pub(super) fn joined(parts: impl IntoIterator<Item = Phrasing>, separator: &str) -> Phrasing {
        let mut pieces = Vec::new();
        for part in parts {
            if !pieces.is_empty() {
                pieces.push(Piece::Text {
                    text: separator.to_owned(),
                    style: Style::default(),
                });
            }
            pieces.extend(part.pieces);
        }
        Phrasing { pieces }
    }
}

#[derive(Debug, Default)]
pub(super) struct Gathering {
    pieces: Vec<Piece>,
    space: bool,
    invisible: String,
    breaks: usize,
}

impl Gathering {
    pub(super) fn text(&mut self, text: &str, style: &Style) {
        let mut rest = text;
        while !rest.is_empty() {
            let word = rest.find(is_unseen).unwrap_or(rest.len());
            if word > 0 {
                self.visible(&rest[..word], style);
                rest = &rest[word..];
            }
            let Some(character) = rest.chars().next() else {
                return;
            };
            if is_space(character) {
                self.space = true;
                self.invisible.clear();
            } else if !self.space {
                self.invisible.push(character);
            }
            rest = &rest[character.len_utf8()..];
        }
    }

    pub(super) fn separate_links(&mut self) {
        if let Some(Piece::Text { style, .. }) = self.pieces.last()
            && style.link.is_some()
        {
            self.space = true;
        }
    }

    pub(super) fn line_break(&mut self) {
        if !self.pieces.is_empty() {
            self.breaks += 1;
        }
        self.space = false;
        self.invisible.clear();
    }

    pub(super) fn finish(&mut self) -> Option<Phrasing> {
        let pieces = std::mem::take(&mut self.pieces);
        *self = Gathering::default();
        (!pieces.is_empty()).then_some(Phrasing { pieces })
    }

    fn visible(&mut self, word: &str, style: &Style) {
        if self.breaks > 0 {
            for _ in 0..self.breaks.min(MOST_BREAKS) {
                self.pieces.push(Piece::Break);
            }
            self.breaks = 0;
        } else if self.space && !self.pieces.is_empty() {
            self.push(" ", style);
        }
        self.space = false;
        if !self.invisible.is_empty() {
            let invisible = std::mem::take(&mut self.invisible);
            self.push(&invisible, style);
        }
        self.push(word, style);
    }

    fn push(&mut self, more: &str, style: &Style) {
        if let Some(Piece::Text { text, style: last }) = self.pieces.last_mut()
            && last == style
        {
            text.push_str(more);
            return;
        }
        self.pieces.push(Piece::Text {
            text: more.to_owned(),
            style: style.clone(),
        });
    }
}

fn is_unseen(character: char) -> bool {
    is_space(character) || (character >= '\u{ad}' && INVISIBLE.contains(&character))
}

fn is_space(character: char) -> bool {
    matches!(character, ' ' | '\t' | '\n' | '\r' | '\u{c}' | '\u{a0}')
}
