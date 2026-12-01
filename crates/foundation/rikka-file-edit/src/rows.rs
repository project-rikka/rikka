const LISTING_WIDTH: usize = 6;

#[derive(Debug)]
pub(crate) struct Unnumbered {
    pub(crate) text: String,
    pub(crate) first: usize,
}

pub(crate) fn is_listed(text: &str) -> bool {
    let mut lines = text.lines().filter(|line| !line.is_empty()).peekable();
    lines.peek().is_some() && lines.all(|line| listed_row(line, LISTING_WIDTH).is_some())
}

pub(crate) fn unnumbered(text: &str) -> Option<Unnumbered> {
    let mut stripped = Vec::new();
    let mut first = None;
    for (offset, line) in text.split('\n').enumerate() {
        if line.is_empty() && first.is_some() {
            stripped.push(line);
            continue;
        }
        let (number, rest) = listed_row(line, 1).or_else(|| matched_row(line))?;
        let first = *first.get_or_insert(number);
        if number != first + offset {
            return None;
        }
        stripped.push(rest);
    }
    Some(Unnumbered {
        text: stripped.join("\n"),
        first: first?,
    })
}

fn listed_row(line: &str, width: usize) -> Option<(usize, &str)> {
    let unpadded = line.trim_start_matches(' ');
    let (number, rest) = numbered(unpadded)?;
    let wide = line.len() - rest.len() >= width;
    rest.strip_prefix('\t')
        .filter(|_| wide)
        .map(|rest| (number, rest))
}

fn matched_row(line: &str) -> Option<(usize, &str)> {
    let (number, rest) = numbered(line)?;
    rest.strip_prefix([':', '-']).map(|rest| (number, rest))
}

fn numbered(text: &str) -> Option<(usize, &str)> {
    let rest = text.trim_start_matches(|c: char| c.is_ascii_digit());
    let number = text[..text.len() - rest.len()].parse().ok()?;
    Some((number, rest))
}
