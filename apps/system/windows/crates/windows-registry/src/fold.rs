use std::cmp::Ordering;

pub(crate) fn fold(text: &str) -> Vec<u16> {
    let mut units = Vec::with_capacity(text.len());
    let mut buffer = [0; 2];
    for character in text.chars() {
        let mut upper = character.to_uppercase();
        let folded = match (upper.next(), upper.next()) {
            (Some(single), None) => single,
            _ => character,
        };
        units.extend_from_slice(folded.encode_utf16(&mut buffer));
    }
    units
}

pub(crate) fn compare(left: &str, right: &str) -> Ordering {
    fold(left).cmp(&fold(right))
}

pub(crate) fn same(left: &str, right: &str) -> bool {
    left == right || fold(left) == fold(right)
}

pub(crate) fn same_path<L: AsRef<str>, R: AsRef<str>>(left: &[L], right: &[R]) -> bool {
    left.len() == right.len() && starts_with(left, right)
}

pub(crate) fn starts_with<P: AsRef<str>, Q: AsRef<str>>(path: &[P], prefix: &[Q]) -> bool {
    path.len() >= prefix.len()
        && path
            .iter()
            .zip(prefix)
            .all(|(component, wanted)| same(component.as_ref(), wanted.as_ref()))
}

pub(crate) fn compare_paths<L: AsRef<str>, R: AsRef<str>>(left: &[L], right: &[R]) -> Ordering {
    left.iter()
        .zip(right)
        .map(|(left, right)| compare(left.as_ref(), right.as_ref()))
        .find(|order| order.is_ne())
        .unwrap_or_else(|| left.len().cmp(&right.len()))
}
