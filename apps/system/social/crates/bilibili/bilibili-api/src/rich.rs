use social_kit::{Mark, Rich};

pub(crate) fn push_linked(rich: &mut Rich, text: &str) {
    let linked = Rich::linked(text);
    let start = rich.text().len();
    rich.push(linked.text());
    for marked in linked.marks() {
        rich.mark(
            marked.range.start + start..marked.range.end + start,
            marked.mark.clone(),
        );
    }
}

pub(crate) fn mark_all(rich: &mut Rich, needle: &str, target: &str) {
    if needle.is_empty() {
        return;
    }
    let found: Vec<usize> = rich
        .text()
        .match_indices(needle)
        .map(|(start, _)| start)
        .collect();
    for start in found {
        let range = start..start + needle.len();
        let overlaps = rich
            .marks()
            .iter()
            .any(|marked| marked.range.start < range.end && range.start < marked.range.end);
        if !overlaps {
            rich.mark(range, Mark::Link(target.to_owned()));
        }
    }
}
