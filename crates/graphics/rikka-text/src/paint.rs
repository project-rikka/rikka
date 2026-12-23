use std::ops::Range;
use std::sync::Arc;

use rikka_svg::ColorScheme;
use rikka_types::Color;

use crate::layout_row::LayoutRow;
use crate::span::{Inks, TextSpan};
use crate::text_layout::TextLayout;

/// Which rows a text paints differently from another, in unscaled units below the text's top.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RowsChanged {
    /// Every row looks the same.
    Nothing,
    /// Rows outside this span look the same.
    Between {
        /// Top of the first row that differs.
        top: f32,
        /// Bottom of the last row that differs.
        bottom: f32,
    },
    /// The texts are set too differently for any row to be kept.
    Everything,
}

#[derive(Clone, Debug)]
pub struct TextPaint {
    pub layout: Arc<TextLayout>,
    pub inks: Inks,
    pub scale: f32,
    pub color_scheme: ColorScheme,
    pub part: Option<Range<usize>>,
}

impl TextPaint {
    #[must_use]
    pub fn new(layout: Arc<TextLayout>) -> Self {
        Self {
            layout,
            inks: Inks::default(),
            scale: 1.0,
            color_scheme: ColorScheme::default(),
            part: None,
        }
    }

    #[must_use]
    pub fn with_part(mut self, part: Range<usize>) -> Self {
        self.part = Some(part);
        self
    }

    #[must_use]
    pub fn draws(&self, offset: Option<usize>) -> bool {
        match &self.part {
            None => true,
            Some(part) => offset.is_some_and(|offset| part.contains(&offset)),
        }
    }

    #[must_use]
    pub fn with_spans(mut self, spans: &[TextSpan]) -> Self {
        self.inks = Inks::from_spans(self.layout.text(), spans);
        self
    }

    #[must_use]
    pub fn scaled(mut self, scale: f32) -> Self {
        self.scale = scale;
        self
    }

    #[must_use]
    pub fn with_color_scheme(mut self, scheme: ColorScheme) -> Self {
        self.color_scheme = scheme;
        self
    }

    #[must_use]
    pub fn ink(&self, offset: Option<usize>) -> Option<Color> {
        self.inks.at(offset?)
    }

    /// Compares what this text and `before` paint, row by row.
    #[must_use]
    pub fn rows_changed(&self, before: &TextPaint) -> RowsChanged {
        if self.scale != before.scale
            || self.color_scheme != before.color_scheme
            || self.layout.font_size() != before.layout.font_size()
        {
            return RowsChanged::Everything;
        }
        if self == before {
            return RowsChanged::Nothing;
        }
        let (mut now, mut was) = (self.layout.rows(), before.layout.rows());
        let mut span: Option<(f32, f32)> = None;
        loop {
            let rows = [now.next(), was.next()];
            if let [Some(now), Some(was)] = &rows
                && self.paints_alike(now, before, was)
            {
                continue;
            }
            if rows.iter().all(Option::is_none) {
                break;
            }
            for row in rows.into_iter().flatten() {
                let (top, bottom) = span.unwrap_or((row.top(), row.bottom()));
                span = Some((top.min(row.top()), bottom.max(row.bottom())));
            }
        }
        span.map_or(RowsChanged::Nothing, |(top, bottom)| RowsChanged::Between {
            top,
            bottom,
        })
    }

    fn paints_alike(&self, row: &LayoutRow<'_>, before: &TextPaint, was: &LayoutRow<'_>) -> bool {
        let same_glyphs = Arc::ptr_eq(&self.layout, &before.layout) || row.is_set_like(was);
        if !same_glyphs {
            return false;
        }
        if self.is_plain() && before.is_plain() {
            return true;
        }
        let looks = |paint: &TextPaint, start: usize, at: u32, end: u32| {
            let offset = (at < end).then_some(start + at as usize);
            (paint.draws(offset), paint.ink(offset))
        };
        let glyphs = row.glyphs();
        let decorated = row
            .decorations()
            .iter()
            .map(|decoration| (decoration.start, u32::MAX));
        glyphs
            .starts
            .iter()
            .copied()
            .zip(glyphs.ends.iter().copied())
            .chain(decorated)
            .all(|(at, end)| {
                looks(self, row.line_start(), at, end) == looks(before, was.line_start(), at, end)
            })
    }

    fn is_plain(&self) -> bool {
        self.inks.is_empty() && self.part.is_none()
    }
}

impl PartialEq for TextPaint {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.layout, &other.layout)
            && self.inks == other.inks
            && self.scale == other.scale
            && self.color_scheme == other.color_scheme
            && self.part == other.part
    }
}

impl From<Arc<TextLayout>> for TextPaint {
    fn from(layout: Arc<TextLayout>) -> Self {
        Self::new(layout)
    }
}
