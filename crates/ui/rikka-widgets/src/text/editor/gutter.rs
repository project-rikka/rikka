use std::fmt::{self, Write};
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::sync::Arc;

use rikka_text::TextSpan;
use rikka_text::{Align as TextAlign, Wrap};
use rikka_theme::{EditorColor, Palette};
use rikka_types::{Color, Point, Rect};
use rustc_hash::FxHasher;

use crate::text::editing::EditingState;
use crate::text::editing::block::Piece;
use crate::text::editing::rows::Rows;
use crate::text::editor::{
    Edit, GUTTER_GAP, GUTTER_INSET, Marker, Marks, TEXT_INSET, TextEditor, TextEditorState,
};
use rikka_ui::text::{TextLayout, TextRun};
use rikka_ui::{PaintCtx, Quad, measure_text};

const SLACK: f32 = 1.0;
const EDIT_WIDTH: f32 = 3.0;
const EDIT_GONE: f32 = 2.0;
const MARKER_INSET: f32 = 4.0;

#[derive(Debug, Default)]
pub(crate) struct Digit {
    measured: Option<(TextRun, f32)>,
}

impl Digit {
    pub(crate) fn width(&mut self, template: &TextRun) -> f32 {
        if let Some((was, width)) = &self.measured
            && was == template
        {
            return *width;
        }
        let width = digit_width(template);
        self.measured = Some((template.clone(), width));
        width
    }
}

pub(crate) fn digit_width(template: &TextRun) -> f32 {
    let run = TextRun {
        content: "0".into(),
        ..template.clone()
    };
    measure_text(&run, None).width
}

#[derive(Debug, Default)]
pub(crate) struct Numbers {
    caches: Vec<GutterCache>,
}

#[derive(Debug)]
struct GutterCache {
    key: Key,
    template: TextRun,
    run: TextRun,
    laid: Arc<TextLayout>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Key {
    first: usize,
    lines: usize,
    rows: u64,
    here: Option<usize>,
    inked: u64,
    width: f32,
    bright: Color,
}

impl Numbers {
    fn sync(
        &mut self,
        editing: &EditingState,
        template: &TextRun,
        width: f32,
        caret_line: usize,
        marks: &Marks,
        palette: Palette,
    ) {
        let pieces = editing.block.pieces();
        self.caches.retain(|numbered| {
            pieces
                .binary_search_by_key(&numbered.key.first, Piece::first)
                .is_ok()
        });
        for piece in pieces {
            let lines = piece.lines();
            let inked = marks.in_lines(lines.clone());
            let key = Key {
                first: lines.start,
                lines: lines.len(),
                rows: rows_digest(&editing.rows, lines.clone()),
                here: lines.contains(&caret_line).then_some(caret_line),
                inked: inks_digest(inked, palette),
                width,
                bright: palette.text,
            };
            let at = self
                .caches
                .partition_point(|numbered| numbered.key.first < key.first);
            match self.caches.get_mut(at) {
                Some(numbered) if numbered.key.first == key.first => {
                    if numbered.key != key || numbered.template != *template {
                        *numbered =
                            GutterCache::build(key, template, &editing.rows, inked, palette);
                    }
                }
                _ => self.caches.insert(
                    at,
                    GutterCache::build(key, template, &editing.rows, inked, palette),
                ),
            }
        }
    }

    fn cached(&self, first: usize) -> Option<&GutterCache> {
        self.caches
            .binary_search_by_key(&first, |numbered| numbered.key.first)
            .ok()
            .map(|at| &self.caches[at])
    }
}

impl GutterCache {
    fn build(
        key: Key,
        template: &TextRun,
        rows: &Rows,
        inked: &[(usize, Marker)],
        palette: Palette,
    ) -> GutterCache {
        let mut numbers = String::new();
        let starts =
            write_numbers(&mut numbers, &key, rows).expect("writing to a String cannot fail");
        let span = |at: usize, color: Color| {
            let end = at + numbers[at..].find('\n').unwrap_or(numbers.len() - at);
            TextSpan::new(at..end).color(color)
        };
        let mut spans: Vec<TextSpan> = key
            .here
            .filter(|here| !inked.iter().any(|(line, _)| line == here))
            .and_then(|here| starts.get(here - key.first))
            .map(|at| span(*at, key.bright))
            .into_iter()
            .collect();
        spans.extend(inked.iter().filter_map(|(line, marker)| {
            Some(span(*starts.get(line - key.first)?, marker.ink(palette)))
        }));
        spans.sort_by_key(|span| span.range.start);
        let run = TextRun {
            content: numbers.into(),
            align: Some(TextAlign::Right),
            wrap: Wrap::None,
            spans: spans.into(),
            ..template.clone()
        };
        let laid = rikka_text::layout_approx(run.as_shape(), Some(key.width));
        GutterCache {
            key,
            template: template.clone(),
            run,
            laid,
        }
    }
}

fn inks_digest(inked: &[(usize, Marker)], palette: Palette) -> u64 {
    let mut hasher = FxHasher::default();
    for (line, marker) in inked {
        line.hash(&mut hasher);
        marker.ink(palette).to_rgba8().hash(&mut hasher);
    }
    hasher.finish()
}

fn rows_digest(rows: &Rows, lines: Range<usize>) -> u64 {
    let mut hasher = FxHasher::default();
    for line in lines {
        rows.row_count(line).hash(&mut hasher);
    }
    hasher.finish()
}

impl TextEditor {
    pub(crate) fn draw_gutter(
        &self,
        state: &mut TextEditorState,
        ctx: &mut PaintCtx<'_>,
        gutter: f32,
        palette: Palette,
        template: &TextRun,
    ) {
        if !self.gutter && self.edits.is_empty() {
            return;
        }
        let editing = &state.editing;
        let frame = editing.frame;
        let room = frame.room;
        let width = gutter - GUTTER_INSET - GUTTER_GAP;
        if self.gutter {
            let caret_line = self.editing.document.content().caret_line_column().0;
            state
                .numbers
                .sync(editing, template, width, caret_line, &self.marks, palette);
        }
        let strip = match self.gutter {
            true => GUTTER_GAP,
            false => TEXT_INSET,
        };
        let marks = room.x() + gutter - strip + (strip - EDIT_WIDTH) / 2.0;
        let count = self.editing.document.line_count();
        let numbers = &state.numbers;
        let editor = ctx.theme().editor();
        ctx.clipped(room, |ctx| {
            ctx.scrolled(Point::new(0.0, frame.scrolled.y), |ctx| {
                for piece in editing.block.pieces() {
                    let top = frame.sheet_top + piece.top(&editing.rows);
                    ctx.part(("gutter", piece.first()), |ctx| {
                        if self.gutter {
                            self.draw_marks(ctx, editing, piece.lines(), gutter, palette);
                        }
                        if let Some(numbered) =
                            numbers.cached(piece.first()).filter(|_| self.gutter)
                        {
                            let height = piece.rows() as f32 * numbered.run.line_height + SLACK;
                            ctx.draw_laid_text(
                                Rect::new(room.x() + GUTTER_INSET, top, width, height),
                                numbered.run.clone(),
                                numbered.laid.clone(),
                                palette.text_muted,
                            );
                        }
                        let lines = piece.lines();
                        let reach = match lines.end >= count {
                            true => lines.start..lines.end + 1,
                            false => lines,
                        };
                        for (line, edit) in self.edits.in_lines(reach) {
                            let y = frame.sheet_top
                                + editing.rows.before(*line) as f32 * frame.line_height;
                            let bar = match edit {
                                Edit::Gone => Rect::new(
                                    marks - EDIT_WIDTH / 2.0,
                                    y - EDIT_GONE / 2.0,
                                    EDIT_WIDTH * 2.0,
                                    EDIT_GONE,
                                ),
                                _ => Rect::new(
                                    marks,
                                    y,
                                    EDIT_WIDTH,
                                    editing.rows.row_count(*line) as f32 * frame.line_height,
                                ),
                            };
                            ctx.draw_quad(
                                Quad::new(bar)
                                    .fill(edit.color(editor))
                                    .radius(EDIT_WIDTH / 2.0),
                            );
                        }
                    });
                }
            });
        });
    }
}

impl TextEditor {
    fn draw_marks(
        &self,
        ctx: &mut PaintCtx<'_>,
        editing: &EditingState,
        lines: Range<usize>,
        gutter: f32,
        palette: Palette,
    ) {
        let frame = editing.frame;
        let left = frame.room.x() + MARKER_INSET;
        let width = gutter - GUTTER_GAP / 2.0 - MARKER_INSET;
        let height = frame.line_height - 2.0;
        for (line, marker) in self.marks.in_lines(lines) {
            let top = frame.sheet_top + editing.rows.before(*line) as f32 * frame.line_height;
            ctx.draw_quad(
                Quad::new(Rect::new(left, top + 1.0, width, height))
                    .fill(marker.color(palette))
                    .radius(height / 2.0),
            );
        }
    }

    pub(crate) fn draw_current_line(
        &self,
        state: &TextEditorState,
        ctx: &mut PaintCtx<'_>,
        gutter: f32,
        palette: Palette,
    ) {
        let Some(line) = self
            .current_line
            .filter(|line| *line < self.editing.document.line_count())
        else {
            return;
        };
        let editing = &state.editing;
        let frame = editing.frame;
        let room = frame.room;
        let top = frame.sheet_top + editing.rows.before(line) as f32 * frame.line_height;
        let height = editing.rows.row_count(line) as f32 * frame.line_height;
        let debug_line = ctx.theme().editor().color(EditorColor::DebugLine);
        ctx.clipped(room, |ctx| {
            ctx.scrolled(Point::new(0.0, frame.scrolled.y), |ctx| {
                ctx.part(("current-line", line), |ctx| {
                    ctx.draw_quad(
                        Quad::new(Rect::new(
                            room.x() + gutter,
                            top,
                            room.width() - gutter,
                            height,
                        ))
                        .fill(debug_line),
                    );
                    ctx.draw_quad(
                        Quad::new(Rect::new(
                            room.x() + gutter - EDIT_WIDTH,
                            top,
                            EDIT_WIDTH,
                            height,
                        ))
                        .fill(palette.warning)
                        .radius(EDIT_WIDTH / 2.0),
                    );
                });
            });
        });
    }

    pub(crate) fn gutter_line(&self, state: &mut TextEditorState, at: Point) -> Option<usize> {
        if !self.gutter || !self.on_gutter_press.is_set() {
            return None;
        }
        let template = state.template.as_ref()?;
        let digit = state.digit.width(template);
        let editing = &state.editing;
        let frame = editing.frame;
        let room = frame.room;
        if !room.contains(at) || at.x >= room.x() + self.gutter_width(digit) {
            return None;
        }
        let row = (at.y - frame.sheet_top - frame.scrolled.y) / frame.line_height;
        if row < 0.0 || !row.is_finite() {
            return None;
        }
        let (line, _) = editing.rows.at(row as u32);
        (line < self.editing.document.line_count()).then_some(line)
    }
}

fn write_numbers(out: &mut String, key: &Key, rows: &Rows) -> Result<Vec<usize>, fmt::Error> {
    let mut starts = Vec::with_capacity(key.lines);
    for line in key.first..key.first + key.lines {
        if line != key.first {
            out.write_char('\n')?;
        }
        starts.push(out.len());
        write!(out, "{}", line + 1)?;
        for _ in 1..rows.row_count(line) {
            out.write_char('\n')?;
        }
    }
    Ok(starts)
}
