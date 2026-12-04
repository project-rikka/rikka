use std::ops::Range;

use rikka_file_edit::Edit;
use rikka_test_property::{Property, Source};

use crate::support::Project;

const LINES: [&str; 6] = ["alpha", "beta gamma", "x = 1;", "if b {", "}", ""];

#[derive(Debug)]
struct Case {
    text: String,
    edits: Vec<(String, String)>,
}

fn snippet(source: &mut Source) -> String {
    source
        .vec(1..=3, |source| source.pick(&LINES))
        .join(if source.bool() { "\n" } else { " " })
}

fn case(source: &mut Source) -> Case {
    let mut text = source.vec(1..=8, |source| source.pick(&LINES)).join("\n");
    if source.bool() {
        text.push('\n');
    }
    let edits = source.vec(1..=3, |source| {
        let old = match source.chance(0.8) {
            true => {
                let start = text.floor_char_boundary(source.int(0..=text.len()));
                let end = text.floor_char_boundary(source.int(start..=text.len()));
                text[start..end].to_owned()
            }
            false => snippet(source),
        };
        let new = match source.chance(0.1) {
            true => old.clone(),
            false => snippet(source),
        };
        (old, new)
    });
    Case { text, edits }
}

#[derive(Debug)]
enum Class {
    Empty,
    Same,
    Unique(Range<usize>),
    Many,
    Missing,
}

fn class(text: &str, old: &str, new: &str) -> Class {
    if old.is_empty() {
        return Class::Empty;
    }
    if old == new {
        return Class::Same;
    }
    let starts: Vec<usize> = (0..text.len())
        .filter(|&at| text[at..].starts_with(old))
        .collect();
    match starts.as_slice() {
        [] => Class::Missing,
        [at] => Class::Unique(*at..*at + old.len()),
        _ => Class::Many,
    }
}

fn replaced(text: &str, spans: &[(Range<usize>, &str)]) -> String {
    let mut sorted: Vec<_> = spans.to_vec();
    sorted.sort_by_key(|(span, _)| span.start);
    let mut out = String::new();
    let mut at = 0;
    for (span, new) in sorted {
        out.push_str(&text[at..span.start]);
        out.push_str(new);
        at = span.end;
    }
    out.push_str(&text[at..]);
    if text.ends_with('\n') && !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

fn expected(case: &Case) -> Option<Result<String, &'static str>> {
    let mut spans = Vec::new();
    for (old, new) in &case.edits {
        match class(&case.text, old, new) {
            Class::Unique(span) => spans.push((span, new.as_str())),
            Class::Empty => return Some(Err("empty_old_string")),
            Class::Same => return Some(Err("unchanged")),
            Class::Many => return Some(Err("ambiguous")),
            Class::Missing => return None,
        }
    }
    let mut sorted: Vec<_> = spans.iter().map(|(span, _)| span.clone()).collect();
    sorted.sort_by_key(|span| span.start);
    if sorted.windows(2).any(|pair| pair[0].end > pair[1].start) {
        return Some(Err("overlap"));
    }
    let model = replaced(&case.text, &spans);
    match model == case.text {
        true => Some(Err("unchanged")),
        false => Some(Ok(model)),
    }
}

#[test]
fn exact_edits_replace_their_one_occurrence_and_refusals_write_nothing() {
    Property::new().cases(96).check(case, |case| {
        let project = Project::open();
        project.write_file("a.txt", &case.text);
        let edits = case
            .edits
            .iter()
            .map(|(old, new)| Edit::new(old.clone(), new.clone()))
            .collect();
        let outcome = project.edit("a.txt", edits);
        let written = project.read_file("a.txt");
        if let Err(error) = &outcome {
            assert_eq!(written, case.text, "a refused edit wrote: {error}");
        }
        match (expected(&case), outcome) {
            (None, _) => {}
            (Some(Ok(model)), Ok(_)) => assert_eq!(written, model),
            (Some(Ok(_)), Err(error)) => {
                assert!(error.starts_with("error: echoed_line"), "refused: {error}");
            }
            (Some(Err(kind)), Err(error)) => {
                assert!(
                    error.starts_with(&format!("error: {kind} ")),
                    "{kind}: {error}"
                );
            }
            (Some(Err(kind)), Ok(summary)) => panic!("expected {kind}, wrote: {summary}"),
        }
    });
}
