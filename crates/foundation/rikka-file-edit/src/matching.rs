use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::HashMap;
use std::ops::Range;

use crate::body::Body;
use crate::diff;
use crate::edit::{Edit, Extent, owner};
use crate::error::{Error, Result};
use crate::fold::{Folded, Tier};
use crate::indent::Indent;
use crate::nearest;
use crate::rows;
use crate::text::cut_line;

const OLD: &str = "old_string";
const END: &str = "old_string_end";
const NEW: &str = "new_string";
const REPLACE_ALL: &str = "replace_all";
const MAX_LISTED: usize = 10;
const MAX_QUOTED: usize = 120;

#[derive(Debug)]
pub(crate) struct Replacement {
    pub(crate) edit: usize,
    pub(crate) span: Range<usize>,
    pub(crate) text: String,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Found {
    pub(crate) tier: Tier,
    pub(crate) replaced: Option<usize>,
}

#[derive(Debug)]
pub(crate) struct Matched {
    pub(crate) replacements: Vec<Replacement>,
    pub(crate) found: Vec<Found>,
}

#[derive(Debug)]
struct Occurrence {
    span: Range<usize>,
    indent: Indent,
}

#[derive(Debug, Default)]
struct Fits {
    count: usize,
    only: Option<(usize, Range<usize>)>,
    heads: Vec<usize>,
    tails: Vec<usize>,
}

#[derive(Clone, Copy, Debug)]
enum Refusal {
    EmptyOldString,
    Unchanged,
    ListingPrefix,
    NoMatch,
    Ambiguous,
}

#[derive(Debug)]
struct Problem {
    refusal: Refusal,
    report: String,
}

impl Problem {
    fn new(refusal: Refusal, report: String) -> Problem {
        Problem { refusal, report }
    }
}

type Placed = std::result::Result<(Found, Vec<Replacement>), Problem>;

pub(crate) fn find(path: &str, body: &Body<'_>, edits: &[Edit]) -> Result<Matched> {
    let search = Search {
        body,
        folds: Default::default(),
    };
    let mut matched = Matched {
        replacements: Vec::new(),
        found: Vec::with_capacity(edits.len()),
    };
    let mut problems = Vec::new();

    for (index, edit) in edits.iter().enumerate() {
        match search.place(index, edits.len(), edit) {
            Ok((found, replacements)) => {
                matched.found.push(found);
                matched.replacements.extend(replacements);
            }
            Err(problem) => problems.push(problem),
        }
    }

    let Some(first) = problems.first() else {
        return Ok(matched);
    };
    let path = path.to_owned();
    let report = problems
        .iter()
        .map(|problem| problem.report.as_str())
        .collect::<Vec<_>>()
        .join("\n\n");
    Err(match first.refusal {
        Refusal::EmptyOldString => Error::EmptyOldString { path, report },
        Refusal::Unchanged => Error::Unchanged { path, report },
        Refusal::ListingPrefix => Error::ListingPrefix { path, report },
        Refusal::NoMatch => Error::NoMatch { path, report },
        Refusal::Ambiguous => Error::Ambiguous { path, report },
    })
}

struct Search<'s, 'a> {
    body: &'s Body<'a>,
    folds: [OnceCell<Folded>; 3],
}

impl Search<'_, '_> {
    fn place(&self, index: usize, count: usize, edit: &Edit) -> Placed {
        let owner = owner(index, count);
        self.check(&owner, edit)?;
        let replacement = |span: Range<usize>, text: String| Replacement {
            edit: index,
            span,
            text,
        };
        match &edit.extent {
            Extent::Once => {
                let (tier, occurrence) = self.once(&owner, edit)?;
                let text = self.replacement(edit, tier, &occurrence);
                let found = Found {
                    tier,
                    replaced: None,
                };
                Ok((found, vec![replacement(occurrence.span, text)]))
            }
            Extent::Everywhere => {
                let (tier, occurrences) = self
                    .first_tier(&edit.old)
                    .ok_or_else(|| self.missing(&owner, OLD, &edit.old))?;
                let replacements: Vec<Replacement> = apart(occurrences)
                    .into_iter()
                    .map(|occurrence| {
                        let text = self.replacement(edit, tier, &occurrence);
                        replacement(occurrence.span, text)
                    })
                    .collect();
                let found = Found {
                    tier,
                    replaced: Some(replacements.len()),
                };
                Ok((found, replacements))
            }
            Extent::Through(end) => {
                let (tier, span, indent) = self.through(&owner, edit, end)?;
                let found = Found {
                    tier,
                    replaced: None,
                };
                Ok((found, vec![replacement(span, indent.reindent(&edit.new))]))
            }
        }
    }

    fn check(&self, owner: &str, edit: &Edit) -> std::result::Result<(), Problem> {
        if edit.old.is_empty() {
            return Err(Problem::new(
                Refusal::EmptyOldString,
                format!(
                    "{owner}{OLD} is empty. Give the text to replace, or write the whole file instead."
                ),
            ));
        }
        match &edit.extent {
            Extent::Through(end) if end.is_empty() => {
                return Err(Problem::new(
                    Refusal::EmptyOldString,
                    format!("{owner}{END} is empty. Give the text the span ends with."),
                ));
            }
            Extent::Once | Extent::Everywhere if edit.old == edit.new => {
                return Err(Problem::new(
                    Refusal::Unchanged,
                    format!("{owner}{OLD} and {NEW} are the same."),
                ));
            }
            _ => {}
        }
        if rows::is_listed(&edit.new) && !rows::is_listed(&edit.old) {
            let first = edit
                .new
                .lines()
                .find(|line| !line.is_empty())
                .unwrap_or_default();
            return Err(Problem::new(
                Refusal::ListingPrefix,
                format!(
                    "{owner}{NEW} keeps the line numbers a numbered listing prints before each line:\n{}\n{NEW} holds only the new text, without numbers.",
                    cut_line(first, MAX_QUOTED)
                ),
            ));
        }
        Ok(())
    }

    fn once(&self, owner: &str, edit: &Edit) -> std::result::Result<(Tier, Occurrence), Problem> {
        let (tier, mut found) = self
            .first_tier(&edit.old)
            .ok_or_else(|| self.missing(owner, OLD, &edit.old))?;
        if found.len() == 1 {
            return Ok((tier, found.remove(0)));
        }
        Err(Problem::new(
            Refusal::Ambiguous,
            format!(
                "{owner}{OLD} occurs {} times{}, at lines {}. Include more of the lines around the one to change, or set {REPLACE_ALL} to change every one.",
                found.len(),
                matched_how(tier),
                self.listed(found.iter().map(|occurrence| &occurrence.span)),
            ),
        ))
    }

    fn through(
        &self,
        owner: &str,
        edit: &Edit,
        end: &str,
    ) -> std::result::Result<(Tier, Range<usize>, Indent), Problem> {
        let mut seen_heads: Option<Vec<Occurrence>> = None;
        let mut seen_tails: Option<Vec<Occurrence>> = None;
        for tier in Tier::ALL {
            let heads = self.occurrences(&edit.old, tier);
            if heads.is_empty() {
                continue;
            }
            let tails = self.occurrences(end, tier);
            let fits = fits(&heads, &tails);
            if let Some((head, span)) = fits.only.clone().filter(|_| fits.count == 1) {
                return Ok((tier, span, heads[head].indent.clone()));
            }
            if fits.count > 1 {
                return Err(Problem::new(
                    Refusal::Ambiguous,
                    format!(
                        "{owner}span fits {} ways{}: {OLD} at lines {}, {END} after it at lines {}. Lengthen {OLD} or {END} until one span fits.",
                        fits.count,
                        matched_how(tier),
                        self.listed(fits.heads.iter().map(|&head| &heads[head].span)),
                        self.listed(fits.tails.iter().map(|&tail| &tails[tail].span)),
                    ),
                ));
            }
            seen_heads.get_or_insert(heads);
            if !tails.is_empty() {
                seen_tails.get_or_insert(tails);
            }
        }

        match (seen_heads, seen_tails) {
            (None, _) => Err(self.missing(owner, OLD, &edit.old)),
            (Some(_), None) => Err(self.missing(owner, END, end)),
            (Some(heads), Some(tails)) => Err(Problem::new(
                Refusal::NoMatch,
                format!(
                    "{owner}{END} does not occur after {OLD}: {OLD} is at lines {}, {END} at lines {}.",
                    self.listed(heads.iter().map(|occurrence| &occurrence.span)),
                    self.listed(tails.iter().map(|occurrence| &occurrence.span)),
                ),
            )),
        }
    }

    fn first_tier(&self, needle: &str) -> Option<(Tier, Vec<Occurrence>)> {
        Tier::ALL
            .into_iter()
            .map(|tier| (tier, self.occurrences(needle, tier)))
            .find(|(_, found)| !found.is_empty())
    }

    fn missing(&self, owner: &str, field: &str, needle: &str) -> Problem {
        let body = self.body;
        if let Some(unnumbered) = rows::unnumbered(needle)
            && !unnumbered.text.trim().is_empty()
            && starts(body.text(), &unnumbered.text)
                .any(|at| body.starts_line(at) && body.line_of(at) + 1 == unnumbered.first)
        {
            return Problem::new(
                Refusal::ListingPrefix,
                format!(
                    "{owner}{field} keeps the line numbers a numbered listing prints before each line; without them it is in the file. Copy only the text after each number."
                ),
            );
        }
        Problem::new(
            Refusal::NoMatch,
            nearest::report(owner, field, needle, body.lines()),
        )
    }

    fn replacement(&self, edit: &Edit, tier: Tier, occurrence: &Occurrence) -> String {
        match tier {
            Tier::Exact => edit.new.clone(),
            _ => kept_lines(
                &edit.old,
                &edit.new,
                &self.body.text()[occurrence.span.clone()],
                &occurrence.indent,
            ),
        }
    }

    fn occurrences(&self, needle: &str, tier: Tier) -> Vec<Occurrence> {
        let source = self.body.text();
        if tier == Tier::Exact {
            return starts(source, needle)
                .map(|at| Occurrence {
                    span: at..at + needle.len(),
                    indent: Indent::Same,
                })
                .collect();
        }

        let folded = Folded::new(needle, tier);
        if folded.text().trim().is_empty() {
            return Vec::new();
        }
        let hay = self.folded(tier);
        starts(hay.text(), folded.text())
            .filter_map(|at| {
                let end = at + folded.text().len();
                let whole = hay.starts_line(at) && hay.ends_line(end);
                if (tier == Tier::Indentation && !whole)
                    || (folded.trimmed_end() && !hay.ends_line(end))
                {
                    return None;
                }
                let span = hay.origin(source, at..end);
                let indent = match tier {
                    Tier::Indentation => Indent::between(needle, &source[span.clone()])?,
                    _ => Indent::Same,
                };
                Some(Occurrence { span, indent })
            })
            .collect()
    }

    fn folded(&self, tier: Tier) -> &Folded {
        self.folds[tier as usize - 1].get_or_init(|| Folded::new(self.body.text(), tier))
    }

    fn listed<'s>(&self, spans: impl Iterator<Item = &'s Range<usize>>) -> String {
        let mut numbers: Vec<usize> = spans
            .map(|span| self.body.line_of(span.start) + 1)
            .collect();
        numbers.dedup();
        let shown: Vec<String> = numbers
            .iter()
            .take(MAX_LISTED)
            .map(usize::to_string)
            .collect();
        match numbers.len() > MAX_LISTED {
            true => format!("{}, …", shown.join(", ")),
            false => shown.join(", "),
        }
    }
}

fn fits(heads: &[Occurrence], tails: &[Occurrence]) -> Fits {
    let mut groups: HashMap<&Indent, Vec<usize>> = HashMap::new();
    for (index, tail) in tails.iter().enumerate() {
        groups.entry(&tail.indent).or_default().push(index);
    }
    let mut earliest: HashMap<&Indent, usize> = HashMap::new();
    let mut fits = Fits::default();

    for (index, head) in heads.iter().enumerate() {
        let Some(group) = groups.get(&head.indent) else {
            continue;
        };
        let first = group.partition_point(|&tail| tails[tail].span.start < head.span.end);
        let count = group.len() - first;
        if count == 0 {
            continue;
        }
        fits.count += count;
        fits.heads.push(index);
        fits.only = Some((index, head.span.start..tails[group[first]].span.end));
        earliest
            .entry(&head.indent)
            .and_modify(|end| *end = (*end).min(head.span.end))
            .or_insert(head.span.end);
    }
    fits.tails = tails
        .iter()
        .enumerate()
        .filter(|(_, tail)| {
            earliest
                .get(&tail.indent)
                .is_some_and(|&end| tail.span.start >= end)
        })
        .map(|(index, _)| index)
        .collect();
    fits
}

fn apart(occurrences: Vec<Occurrence>) -> Vec<Occurrence> {
    let mut kept: Vec<Occurrence> = Vec::with_capacity(occurrences.len());
    for occurrence in occurrences {
        if kept
            .last()
            .is_none_or(|last| last.span.end <= occurrence.span.start)
        {
            kept.push(occurrence);
        }
    }
    kept
}

fn starts<'h>(hay: &'h str, needle: &'h str) -> impl Iterator<Item = usize> + 'h {
    let mut from = 0;
    std::iter::from_fn(move || {
        let at = from + hay.get(from..)?.find(needle)?;
        from = at + hay[at..].chars().next().map_or(1, char::len_utf8);
        Some(at)
    })
}

fn kept_lines(old: &str, new: &str, found: &str, indent: &Indent) -> String {
    let written: Vec<&str> = old.split('\n').collect();
    let present: Vec<&str> = found.split('\n').collect();
    let lines: Vec<&str> = new.split('\n').collect();

    let mut kept: Vec<Cow<'_, str>> = Vec::with_capacity(lines.len());
    let mut base = 0;
    for hunk in diff::changes(&written, &lines) {
        kept.extend(
            present[base..hunk.base.start]
                .iter()
                .map(|line| Cow::Borrowed(*line)),
        );
        kept.extend(
            lines[hunk.side.clone()]
                .iter()
                .map(|line| indent.apply(line)),
        );
        base = hunk.base.end;
    }
    kept.extend(present[base..].iter().map(|line| Cow::Borrowed(*line)));
    kept.join("\n")
}

fn matched_how(tier: Tier) -> String {
    tier.describe()
        .map(|how| format!(" when matched {how}"))
        .unwrap_or_default()
}
