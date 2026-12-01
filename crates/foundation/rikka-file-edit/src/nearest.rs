use std::collections::HashMap;
use std::ops::Range;

use crate::excerpt::Excerpt;
use crate::text::cut_line;

const MIN_FRAGMENT: usize = 4;
const MAX_QUOTED: usize = 200;

pub(crate) fn report(owner: &str, field: &str, needle: &str, lines: &[&str]) -> String {
    let written: Vec<&str> = needle
        .strip_suffix('\n')
        .unwrap_or(needle)
        .split('\n')
        .collect();
    let Some(start) = closest(&written, lines) else {
        return format!("{owner}{field} is not in the file, and none of its lines is either.");
    };

    let shown = start.max(0) as usize
        ..(start + written.len() as isize).clamp(0, lines.len() as isize) as usize;
    let mut report = vec![format!("{owner}{field} is not in the file.")];
    if let Some(at) = (0..written.len()).find(|&at| !fits(&written, at, lines, start)) {
        let found = usize::try_from(start + at as isize)
            .ok()
            .and_then(|line| lines.get(line).map(|text| (line, *text)));
        report.push(match found {
            Some((line, text)) => format!(
                "Its line {} differs from line {}:\n{}",
                at + 1,
                line + 1,
                quoted(&[(field, written[at]), ("file", text)])
            ),
            None => format!(
                "Its line {} runs past the end of the file:\n{}",
                at + 1,
                quoted(&[(field, written[at])])
            ),
        });
    }
    report.push(format!(
        "{} read:\n{}",
        span_name(&shown),
        Excerpt::of(lines, std::slice::from_ref(&shown))
    ));
    report.push(format!("Copy {field} exactly from these lines."));
    report.join("\n")
}

fn closest(written: &[&str], lines: &[&str]) -> Option<isize> {
    let mut votes: HashMap<isize, usize> = HashMap::new();
    for (at, line) in written.iter().enumerate() {
        let wanted = line.trim();
        if wanted.is_empty() {
            continue;
        }
        for (number, text) in lines.iter().enumerate() {
            let present = text.trim();
            if present == wanted || (wanted.len() >= MIN_FRAGMENT && present.contains(wanted)) {
                *votes.entry(number as isize - at as isize).or_default() += 1;
            }
        }
    }
    votes
        .into_iter()
        .max_by(|(one, one_votes), (other, other_votes)| {
            one_votes.cmp(other_votes).then(other.cmp(one))
        })
        .map(|(start, _)| start)
}

fn fits(written: &[&str], at: usize, lines: &[&str], start: isize) -> bool {
    let Some(text) = usize::try_from(start + at as isize)
        .ok()
        .and_then(|line| lines.get(line))
    else {
        return false;
    };
    let line = written[at];
    let (first, last) = (at == 0, at + 1 == written.len());
    match (first, last) {
        (true, true) => text.contains(line),
        (true, false) => text.ends_with(line),
        (false, true) => text.starts_with(line),
        (false, false) => *text == line,
    }
}

fn quoted(rows: &[(&str, &str)]) -> String {
    let width = rows.iter().map(|(label, _)| label.len()).max().unwrap_or(0) + 2;
    let spacing_only = rows.windows(2).all(|pair| {
        let bare = |text: &str| text.split_whitespace().collect::<String>();
        bare(pair[0].1) == bare(pair[1].1)
    });
    rows.iter()
        .map(|(label, text)| {
            let text = cut_line(text, MAX_QUOTED);
            match spacing_only && rows.len() > 1 {
                true => format!("{label:>width$}: {text:?}"),
                false => format!("{label:>width$}: {text}"),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn span_name(span: &Range<usize>) -> String {
    match span.len() {
        0 | 1 => format!("Line {}", span.start + 1),
        _ => format!("Lines {}-{}", span.start + 1, span.end),
    }
}
