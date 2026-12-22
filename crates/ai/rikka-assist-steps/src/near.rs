use rikka_prompt::listed;

const MOST: usize = 6;

/// Refuses a name nobody knows, offering the closest of the known ones or, when
/// none comes close, all of them.
#[must_use]
pub fn unknown<'a>(what: &str, name: &str, among: impl IntoIterator<Item = &'a str>) -> String {
    let among: Vec<&str> = among.into_iter().collect();
    let mut near: Vec<(usize, &str)> = among
        .iter()
        .filter_map(|known| Some((closeness(name, known)?, *known)))
        .collect();
    near.sort_by_key(|(distance, _)| *distance);
    near.truncate(MOST);
    match (among.is_empty(), near.is_empty()) {
        (true, _) => format!("there is no {what} \"{name}\", and none to name"),
        (_, true) => format!("there is no {what} \"{name}\"; use {}", listed(among)),
        (_, false) => format!(
            "there is no {what} \"{name}\"; did you mean {}",
            listed(near.into_iter().map(|(_, known)| known))
        ),
    }
}

fn closeness(asked: &str, known: &str) -> Option<usize> {
    let (asked, known) = (asked.to_lowercase(), known.to_lowercase());
    if asked.is_empty() {
        return None;
    }
    let distance = distance(&asked, &known);
    let shares = known.contains(&asked)
        || asked.contains(&known)
        || asked
            .split(['.', '_', ' '])
            .any(|part| part.len() > 3 && known.contains(part));
    (shares || distance <= 2.max(asked.chars().count() / 4)).then_some(distance)
}

fn distance(from: &str, to: &str) -> usize {
    let to: Vec<char> = to.chars().collect();
    let mut row: Vec<usize> = (0..=to.len()).collect();
    for (down, a) in from.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = down + 1;
        for (across, b) in to.iter().enumerate() {
            let replaced = diagonal + usize::from(a != *b);
            diagonal = row[across + 1];
            row[across + 1] = replaced.min(diagonal + 1).min(row[across] + 1);
        }
    }
    row[to.len()]
}
