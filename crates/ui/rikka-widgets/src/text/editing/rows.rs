use rikka_sync::Mutex;
use std::ops::{AddAssign, Range, SubAssign};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use rikka_sum_tree::SumTree;
use rikka_text::{Text, TextShape};
use rikka_ui::Family;
use rikka_ui::in_background;
use rikka_ui::text::{BULLET, DisplayRevision, DisplayText, Splice, TextRun};
use rustc_hash::FxHashMap;

const WIDEST_ADVANCE_PER_BYTE: f32 = 1.0;

const AVERAGE_ADVANCE_PER_BYTE: f32 = 0.5;

const KEPT_LINES: usize = 4096;

const MARGIN: usize = 64;

const WORTH_GUESSING: usize = 512;

#[derive(Clone, Debug, PartialEq)]
struct Shaping {
    width: f32,
    size: f32,
    line_height: f32,
    tab_width: u16,
    family: Family,
    bullets: bool,
}

impl Shaping {
    fn widened(&self, other: &Shaping) -> bool {
        self.size == other.size
            && self.line_height == other.line_height
            && self.tab_width == other.tab_width
            && self.family == other.family
            && self.bullets == other.bullets
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Read {
    shown: DisplayRevision,
    revision: u64,
    composing: Option<usize>,
}

#[derive(Debug, Default)]
struct Handoff {
    abandoned: AtomicBool,
    counted: Mutex<Option<Vec<(usize, u32)>>>,
}

impl Handoff {
    fn abandoned(&self) -> bool {
        self.abandoned.load(Ordering::Relaxed)
    }

    fn hand_over(&self, rows: Vec<(usize, u32)>) {
        *self.counted.lock() = Some(rows);
    }

    fn take(&self) -> Option<Vec<(usize, u32)>> {
        self.counted.lock().take()
    }
}

#[derive(Debug)]
struct Pending {
    read: Read,
    width: u32,
    handoff: Arc<Handoff>,
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.handoff.abandoned.store(true, Ordering::Relaxed);
    }
}

#[derive(Debug, Default)]
pub(crate) struct Rows {
    shaping: Option<Shaping>,
    read: Option<Read>,
    last_read: Option<(u64, u64)>,
    index: Index,
    lines: usize,
    measured: FxHashMap<Box<str>, u32>,
    pending: Option<Pending>,
}

impl Rows {
    pub(crate) fn sync(
        &mut self,
        shown: &DisplayText<'_>,
        template: &TextRun,
        width: Option<f32>,
        near: Range<usize>,
    ) -> i64 {
        let content = shown.content();
        let read = (content.id(), content.revision());
        let anchor = near.start;
        let was = (self.last_read.replace(read) == Some(read)).then(|| self.before(anchor));
        self.count(shown, template, width, near);
        was.map_or(0, |was| i64::from(self.before(anchor)) - i64::from(was))
    }

    fn count(
        &mut self,
        shown: &DisplayText<'_>,
        template: &TextRun,
        width: Option<f32>,
        near: Range<usize>,
    ) {
        self.lines = shown.line_count();
        let Some(width) = width.filter(|width| *width > 0.0) else {
            self.forget();
            return;
        };
        let shaping = Shaping {
            width,
            size: template.size,
            line_height: template.line_height,
            tab_width: template.tab_width,
            family: template.family.clone(),
            bullets: shown.is_secret(),
        };
        let read = Read {
            shown: shown.revision(),
            revision: shown.content().revision(),
            composing: shown.composing_line(),
        };
        let mut counting = RowMeasurer::new(template, width, std::mem::take(&mut self.measured));
        match &self.shaping {
            Some(cached) if *cached == shaping => {
                self.take_counted(read, &shaping);
                if self.read != Some(read) && !self.caught_up(shown, read, &mut counting) {
                    self.recount(shown, read, &mut counting, near);
                }
            }
            Some(cached) if cached.widened(&shaping) && self.guesses(read) => {
                let was = cached.width;
                counting.measured.clear();
                self.pending = None;
                self.guess(shown, read, &mut counting, near, was);
            }
            _ => {
                self.forget();
                counting.measured.clear();
                self.recount(shown, read, &mut counting, near);
            }
        }
        self.measured = counting.measured;
        self.shaping = Some(shaping);
        self.read = Some(read);
        if self.pending.is_none() && self.index.guessing() {
            self.count_behind(shown, template, width, read);
        }
    }

    pub(crate) fn settle(
        &mut self,
        shown: &DisplayText<'_>,
        template: &TextRun,
        lines: Range<usize>,
    ) -> bool {
        let (Some(shaping), Some(read)) = (&self.shaping, self.read) else {
            return false;
        };
        let guessed: Vec<usize> = lines.filter(|line| self.index.guessed(*line)).collect();
        if guessed.is_empty() {
            return false;
        }
        let mut counting =
            RowMeasurer::new(template, shaping.width, std::mem::take(&mut self.measured));
        for line in guessed {
            let rows = counting.rows(shown, line, read.composing);
            self.index.settle(line, rows);
        }
        self.measured = counting.measured;
        true
    }

    pub(crate) fn counting(&self) -> bool {
        self.pending.is_some()
    }

    fn guesses(&self, read: Read) -> bool {
        self.read == Some(read) && self.lines >= WORTH_GUESSING && self.index.len() == self.lines
    }

    fn guess(
        &mut self,
        shown: &DisplayText<'_>,
        read: Read,
        counting: &mut RowMeasurer<'_>,
        near: Range<usize>,
        was: f32,
    ) {
        let near = around(near, self.lines);
        let stretch = was / counting.width;
        let index = &self.index;
        let rows: Vec<LineRows> = (0..self.lines)
            .map(|line| {
                if near.contains(&line) || read.composing == Some(line) {
                    return LineRows::counted(counting.rows(shown, line, read.composing));
                }
                let cached = index.height(line);
                let rows = match cached {
                    1 if stretch <= 1.0 => 1,
                    _ => ((cached as f32 * stretch).round() as u32).max(1),
                };
                match cached > 1 || stretch > 1.0 {
                    true => LineRows::guessed(rows),
                    false => LineRows::counted(rows),
                }
            })
            .collect();
        self.index.fill(rows);
    }

    fn recount(
        &mut self,
        shown: &DisplayText<'_>,
        read: Read,
        counting: &mut RowMeasurer<'_>,
        near: Range<usize>,
    ) {
        self.pending = None;
        if self.lines < WORTH_GUESSING {
            let rows: Vec<LineRows> = (0..self.lines)
                .map(|line| LineRows::counted(counting.rows(shown, line, read.composing)))
                .collect();
            self.index.fill(rows);
            return;
        }
        let near = around(near, self.lines);
        let per_row = counting.width / (counting.template.size * AVERAGE_ADVANCE_PER_BYTE);
        let rows: Vec<LineRows> = (0..self.lines)
            .map(|line| {
                if near.contains(&line) || read.composing == Some(line) {
                    return LineRows::counted(counting.rows(shown, line, read.composing));
                }
                let drawn = shown.line_range(line);
                let bytes = (drawn.end - drawn.start) as f32;
                LineRows::guessed(((bytes / per_row).ceil() as u32).max(1))
            })
            .collect();
        self.index.fill(rows);
    }

    fn count_behind(
        &mut self,
        shown: &DisplayText<'_>,
        template: &TextRun,
        width: f32,
        read: Read,
    ) {
        let lines: Vec<usize> = (0..self.lines)
            .filter(|line| self.index.guessed(*line))
            .collect();
        let rope = shown.content().rope().clone();
        let bullets = shown.is_secret();
        let handoff = Arc::new(Handoff::default());
        let job = Arc::clone(&handoff);
        let template = template.clone();
        let certain = certain_bytes(&template, width);
        in_background(move || {
            let mut text = String::new();
            let mut counted = Vec::with_capacity(lines.len());
            for line in lines {
                if job.abandoned() {
                    return;
                }
                let drawn = rope.line_span(line);
                text.clear();
                match bullets {
                    true => {
                        let letters = rope.byte_to_char(drawn.end) - rope.byte_to_char(drawn.start);
                        text.extend(std::iter::repeat_n(BULLET, letters));
                    }
                    false => text.extend(rope.chunks(drawn)),
                }
                let rows = match (text.len() as f32) < certain && !text.contains('\t') {
                    true => 1,
                    false => rows_of(&template, width, &text),
                };
                counted.push((line, rows));
            }
            job.hand_over(counted);
        });
        self.pending = Some(Pending {
            read,
            width: width.to_bits(),
            handoff,
        });
    }

    fn take_counted(&mut self, read: Read, shaping: &Shaping) {
        let Some(pending) = &self.pending else {
            return;
        };
        if pending.read != read || pending.width != shaping.width.to_bits() {
            self.pending = None;
            return;
        }
        let Some(counted) = pending.handoff.take() else {
            return;
        };
        self.pending = None;
        for (line, rows) in counted {
            if self.index.guessed(line) {
                self.index.settle(line, rows);
            }
        }
    }

    fn caught_up(
        &mut self,
        shown: &DisplayText<'_>,
        read: Read,
        counting: &mut RowMeasurer<'_>,
    ) -> bool {
        let Some(cached) = self.read else {
            return false;
        };
        if self.index.is_empty() {
            return false;
        }
        let Some(mut splices) = shown.content().changes_since(cached.revision) else {
            return false;
        };
        let mut composed = cached.composing;
        match (splices.next(), splices.next()) {
            (Some(only), None) => {
                let replaced = Replaced::by(&only);
                let counted: Vec<LineRows> = (replaced.first..replaced.first + replaced.now)
                    .map(|line| LineRows::counted(counting.rows(shown, line, read.composing)))
                    .collect();
                self.index.splice(replaced.first, replaced.before, counted);
                composed = composed.and_then(|line| replaced.moved(line));
            }
            (Some(one), Some(two)) => {
                for splice in [one, two].into_iter().chain(splices) {
                    let replaced = Replaced::by(&splice);
                    self.index.splice(
                        replaced.first,
                        replaced.before,
                        std::iter::repeat_n(LineRows::guessed(1), replaced.now),
                    );
                    composed = composed.and_then(|line| replaced.moved(line));
                }
            }
            (None, _) => {}
        }

        for line in [composed, read.composing].into_iter().flatten() {
            if line < self.lines {
                let rows = counting.rows(shown, line, read.composing);
                self.index.settle(line, rows);
            }
        }
        self.index.len() == self.lines
    }

    fn forget(&mut self) {
        self.shaping = None;
        self.read = None;
        self.measured = FxHashMap::default();
        self.index = Index::default();
        self.pending = None;
    }

    fn wraps(&self) -> bool {
        !self.index.is_empty()
    }

    pub(crate) fn before(&self, line: usize) -> u32 {
        match self.wraps() {
            true => self.index.before(line.min(self.lines)),
            false => line.min(self.lines) as u32,
        }
    }

    pub(crate) fn total(&self) -> u32 {
        self.before(self.lines)
    }

    pub(crate) fn row_count(&self, line: usize) -> u32 {
        self.before(line + 1)
            .saturating_sub(self.before(line))
            .max(1)
    }

    pub(crate) fn at(&self, row: u32) -> (usize, u32) {
        if !self.wraps() {
            let line = (row as usize).min(self.lines.saturating_sub(1));
            return (line, 0);
        }
        self.index.at(row, self.lines)
    }
}

struct Replaced {
    first: usize,
    before: usize,
    now: usize,
}

impl Replaced {
    fn by(splice: &Splice) -> Replaced {
        let first = splice.start_place.row;
        Replaced {
            first,
            before: splice.old_end_place.row + 1 - first,
            now: splice.new_end_place.row + 1 - first,
        }
    }

    fn moved(&self, line: usize) -> Option<usize> {
        match line {
            line if line < self.first => Some(line),
            line if line < self.first + self.before => None,
            line => Some(line - self.before + self.now),
        }
    }
}

fn around(near: Range<usize>, lines: usize) -> Range<usize> {
    near.start.saturating_sub(MARGIN)..(near.end + MARGIN).min(lines)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct LineRows {
    rows: u32,
    guessed: u32,
}

impl LineRows {
    fn counted(rows: u32) -> LineRows {
        LineRows { rows, guessed: 0 }
    }

    fn guessed(rows: u32) -> LineRows {
        LineRows { rows, guessed: 1 }
    }
}

impl AddAssign for LineRows {
    fn add_assign(&mut self, other: LineRows) {
        self.rows += other.rows;
        self.guessed += other.guessed;
    }
}

impl SubAssign for LineRows {
    fn sub_assign(&mut self, other: LineRows) {
        self.rows -= other.rows;
        self.guessed -= other.guessed;
    }
}

#[derive(Debug, Default)]
struct Index {
    lines: SumTree<LineRows>,
}

impl Index {
    fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    fn len(&self) -> usize {
        self.lines.len()
    }

    fn height(&self, line: usize) -> u32 {
        self.lines.get(line).map_or(1, |counted| counted.rows)
    }

    fn guessing(&self) -> bool {
        self.lines.total().guessed > 0
    }

    fn guessed(&self, line: usize) -> bool {
        self.lines
            .get(line)
            .is_some_and(|counted| counted.guessed > 0)
    }

    fn fill(&mut self, rows: Vec<LineRows>) {
        self.lines = rows.into_iter().collect();
    }

    fn splice(&mut self, at: usize, removed: usize, rows: impl IntoIterator<Item = LineRows>) {
        let at = at.min(self.lines.len());
        let end = (at + removed).min(self.lines.len());
        self.lines.splice(at..end, rows);
    }

    fn settle(&mut self, line: usize, rows: u32) {
        if line < self.lines.len() {
            self.lines.set(line, LineRows::counted(rows));
        }
    }

    fn before(&self, line: usize) -> u32 {
        self.lines.before(line).rows
    }

    fn at(&self, row: u32, lines: usize) -> (usize, u32) {
        let (line, above) = self.lines.find(|above| above.rows <= row);
        (line.min(lines.saturating_sub(1)), row - above.rows)
    }
}

struct RowMeasurer<'a> {
    template: &'a TextRun,
    width: f32,
    certain: f32,
    measured: FxHashMap<Box<str>, u32>,
    line: String,
}

impl<'a> RowMeasurer<'a> {
    fn new(template: &'a TextRun, width: f32, measured: FxHashMap<Box<str>, u32>) -> Self {
        RowMeasurer {
            template,
            width,
            certain: certain_bytes(template, width),
            measured,
            line: String::new(),
        }
    }

    fn rows(&mut self, shown: &DisplayText<'_>, line: usize, composing: Option<usize>) -> u32 {
        let composed = composing == Some(line);
        let drawn = shown.line_range(line);
        let short = ((drawn.end - drawn.start) as f32) < self.certain && !composed;
        if short && !tabbed(shown, line) {
            return 1;
        }
        self.line.clear();
        shown.line_into(line, &mut self.line);
        let text = std::mem::take(&mut self.line);
        let rows = match composed {
            true => rows_of(self.template, self.width, &text),
            false => self.remembered(&text),
        };
        self.line = text;
        rows
    }

    fn remembered(&mut self, line: &str) -> u32 {
        if let Some(rows) = self.measured.get(line) {
            return *rows;
        }
        let rows = rows_of(self.template, self.width, line);
        if self.measured.len() < KEPT_LINES {
            self.measured.insert(line.into(), rows);
        }
        rows
    }
}

fn certain_bytes(template: &TextRun, width: f32) -> f32 {
    width / (template.size * WIDEST_ADVANCE_PER_BYTE)
}

fn rows_of(template: &TextRun, width: f32, line: &str) -> u32 {
    if line.is_empty() {
        return 1;
    }
    let text = Text::new(line);
    let shape = TextShape {
        text: &text,
        ..template.as_shape()
    };
    rikka_text::layout(shape, Some(width)).row_count().max(1) as u32
}

fn tabbed(shown: &DisplayText<'_>, line: usize) -> bool {
    let content = shown.content();
    content
        .rope()
        .chunks(content.line_range(line))
        .any(|chunk| chunk.contains('\t'))
}
