use std::ops::Range;
use std::sync::Arc;

use rikka_theme::Palette;
use rikka_types::Color;

const DISABLED_ALPHA: f32 = 0.45;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marker {
    Breakpoint,
    ConditionalBreakpoint,
    Logpoint,
    DisabledBreakpoint,
}

impl Marker {
    pub(crate) fn color(self, palette: Palette) -> Color {
        match self {
            Marker::Breakpoint => palette.accent,
            Marker::ConditionalBreakpoint => palette.warning,
            Marker::Logpoint => palette.success,
            Marker::DisabledBreakpoint => palette.accent.with_alpha(DISABLED_ALPHA),
        }
    }

    pub(crate) fn ink(self, palette: Palette) -> Color {
        match self {
            Marker::Breakpoint | Marker::DisabledBreakpoint => palette.on_accent,
            Marker::ConditionalBreakpoint => palette.on_warning,
            Marker::Logpoint => palette.on_success,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    lines: Arc<[(usize, Marker)]>,
}

impl Marks {
    #[must_use]
    pub fn new(lines: impl IntoIterator<Item = (usize, Marker)>) -> Marks {
        let mut lines: Vec<(usize, Marker)> = lines.into_iter().collect();
        lines.sort_by_key(|(line, _)| *line);
        lines.dedup_by_key(|(line, _)| *line);
        Marks {
            lines: lines.into(),
        }
    }

    pub(crate) fn in_lines(&self, lines: Range<usize>) -> &[(usize, Marker)] {
        let start = self.lines.partition_point(|(line, _)| *line < lines.start);
        let end = self.lines.partition_point(|(line, _)| *line < lines.end);
        &self.lines[start..end]
    }
}
