use std::cell::OnceCell;
use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;

use rikka_grammars::{Grammar, SyntaxTree};

use crate::anchor::Anchor;
use crate::diff;
use crate::edit::Edit;
use crate::shown::Version;

#[derive(Debug)]
pub(crate) enum Rebase {
    Kept,
    Moved { edits: Vec<Edit>, moves: Vec<Move> },
    Changed(Vec<Earlier>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Move {
    pub(crate) from: usize,
    pub(crate) to: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Earlier {
    pub(crate) anchor: Anchor,
    pub(crate) near: usize,
}

impl Rebase {
    pub(crate) fn edits<'a>(&'a self, requested: &'a [Edit]) -> &'a [Edit] {
        match self {
            Rebase::Moved { edits, .. } => edits,
            _ => requested,
        }
    }

    pub(crate) fn moves(&self) -> &[Move] {
        match self {
            Rebase::Moved { moves, .. } => moves,
            _ => &[],
        }
    }

    pub(crate) fn earlier(&self) -> &[Earlier] {
        match self {
            Rebase::Changed(earlier) => earlier,
            _ => &[],
        }
    }
}

pub(crate) fn rebase(path: &Path, edits: &[Edit], current: &[&str], shown: &[Version]) -> Rebase {
    let anchors: Vec<Anchor> = edits.iter().flat_map(Edit::anchors).collect();
    let reversed = edits.iter().any(
        |edit| matches!(edit, Edit::Replace { first, last, .. } if last.line() < first.line()),
    );
    if reversed
        || anchors.iter().all(|anchor| anchor.matches(current))
        || anchors.iter().any(|anchor| !anchor.is_tagged())
    {
        return Rebase::Kept;
    }
    let Some(read) = shown
        .iter()
        .map(Version::lines)
        .find(|lines| anchors.iter().all(|anchor| anchor.matches(lines)))
    else {
        return Rebase::Kept;
    };

    let remap = Remap::new(path, &read, current);
    match remap.rebase(edits) {
        Some((edits, moves)) => Rebase::Moved { edits, moves },
        None => Rebase::Changed(
            anchors
                .into_iter()
                .map(|anchor| Earlier {
                    anchor,
                    near: remap.near(anchor.line()),
                })
                .collect(),
        ),
    }
}

#[derive(Clone, Copy)]
enum Gap {
    Above,
    Below,
}

struct Remap<'a> {
    path: &'a Path,
    read: &'a [&'a str],
    current: &'a [&'a str],
    map: Vec<Option<usize>>,
    read_counts: HashMap<&'a str, usize>,
    current_counts: HashMap<&'a str, usize>,
    trees: OnceCell<Option<(SyntaxTree, SyntaxTree)>>,
}

impl<'a> Remap<'a> {
    fn new(path: &'a Path, read: &'a [&'a str], current: &'a [&'a str]) -> Remap<'a> {
        Remap {
            path,
            read,
            current,
            map: unchanged(read, current),
            read_counts: counts(read),
            current_counts: counts(current),
            trees: OnceCell::new(),
        }
    }

    fn trees(&self) -> Option<&(SyntaxTree, SyntaxTree)> {
        self.trees
            .get_or_init(|| {
                let grammar = Grammar::for_path(self.path)?;
                Some((
                    grammar.syntax_tree(&self.read.join("\n"))?,
                    grammar.syntax_tree(&self.current.join("\n"))?,
                ))
            })
            .as_ref()
    }

    fn near(&self, line: usize) -> usize {
        let at = line - 1;
        let nearest = (0..self.read.len())
            .filter_map(|from| Some((from.abs_diff(at), from, self.mapped(from)?)))
            .min();
        match nearest {
            Some((_, from, to)) => (to + 1 + at).saturating_sub(from),
            None => line,
        }
    }

    fn rebase(&self, edits: &[Edit]) -> Option<(Vec<Edit>, Vec<Move>)> {
        let mut moves: Vec<Move> = Vec::new();
        let mut rebased = Vec::with_capacity(edits.len());
        for edit in edits {
            let (span, gap) = match edit {
                Edit::Replace { first, last, .. } => (first.line() - 1..last.line(), None),
                Edit::InsertAfter { anchor, .. } => {
                    (anchor.line() - 1..anchor.line(), Some(Gap::Below))
                }
                Edit::InsertBefore { anchor, .. } => {
                    (anchor.line() - 1..anchor.line(), Some(Gap::Above))
                }
            };
            let offset = self.offset(&span)?;
            if !self.keeps_neighbours(&span, offset, gap) || !self.keeps_constructs(edit, offset) {
                return None;
            }
            let moved = edit.moved(|anchor| {
                let to = self.mapped(anchor.line() - 1)? + 1;
                if to != anchor.line() && !moves.iter().any(|known| known.from == anchor.line()) {
                    moves.push(Move {
                        from: anchor.line(),
                        to,
                    });
                }
                Some(Anchor::of(to, self.current[to - 1]))
            })?;
            rebased.push(moved);
        }
        moves.sort_by_key(|moved| moved.from);
        Some((rebased, moves))
    }

    fn offset(&self, span: &Range<usize>) -> Option<isize> {
        let mut offset = None;
        for line in span.clone() {
            let shift = self.shift(line)?;
            if *offset.get_or_insert(shift) != shift {
                return None;
            }
        }
        offset
    }

    fn mapped(&self, line: usize) -> Option<usize> {
        self.map.get(line).copied().flatten()
    }

    fn shift(&self, line: usize) -> Option<isize> {
        let to = self.mapped(line)?;
        Some(to as isize - line as isize)
    }

    fn aligned(&self, line: usize, offset: isize) -> bool {
        self.shift(line) == Some(offset)
    }

    fn keeps_neighbours(&self, span: &Range<usize>, offset: isize, gap: Option<Gap>) -> bool {
        let above = span.start.checked_sub(1);
        let below = Some(span.end).filter(|&below| below < self.read.len());
        let aligned = |neighbour: Option<usize>| neighbour.map(|line| self.aligned(line, offset));
        let gap_kept = match gap {
            None => true,
            Some(Gap::Above) => {
                aligned(above).unwrap_or(span.start.checked_add_signed(offset) == Some(0))
            }
            Some(Gap::Below) => aligned(below)
                .unwrap_or(span.end.checked_add_signed(offset) == Some(self.current.len())),
        };
        let repeated = span.clone().any(|line| {
            repeats(&self.read_counts, self.read[line])
                || self
                    .mapped(line)
                    .is_some_and(|to| repeats(&self.current_counts, self.current[to]))
        });
        let held = match (aligned(above), aligned(below)) {
            (None, None) => false,
            (Some(above), None) => above,
            (None, Some(below)) => below,
            (Some(above), Some(below)) if repeated => above && below,
            (Some(above), Some(below)) => above || below,
        };
        gap_kept && held
    }

    fn keeps_constructs(&self, edit: &Edit, offset: isize) -> bool {
        let Some((read_tree, current_tree)) = self.trees() else {
            return true;
        };
        edit.anchors().iter().all(|anchor| {
            let line = anchor.line();
            line.checked_add_signed(offset).is_some_and(|to| {
                constructs(read_tree, self.read, line) == constructs(current_tree, self.current, to)
            })
        })
    }
}

fn constructs<'t>(tree: &SyntaxTree, lines: &[&'t str], line: usize) -> Vec<(u16, &'t str)> {
    tree.enclosing(line)
        .into_iter()
        .map(|construct| {
            let opener = lines.get(construct.line - 1).copied().unwrap_or_default();
            (construct.kind_id, opener.trim())
        })
        .collect()
}

fn unchanged(read: &[&str], current: &[&str]) -> Vec<Option<usize>> {
    let mut map = Vec::with_capacity(read.len());
    let mut side = 0;
    for hunk in diff::changes(read, current) {
        map.extend((side..).take(hunk.base.start - map.len()).map(Some));
        map.extend(std::iter::repeat_n(None, hunk.base.len()));
        side = hunk.side.end;
    }
    map.extend((side..).take(read.len() - map.len()).map(Some));
    map
}

fn counts<'a>(lines: &[&'a str]) -> HashMap<&'a str, usize> {
    let mut counts = HashMap::with_capacity(lines.len());
    for line in lines {
        *counts.entry(*line).or_default() += 1;
    }
    counts
}

fn repeats(counts: &HashMap<&str, usize>, line: &str) -> bool {
    counts.get(line).is_some_and(|&count| count > 1)
}
