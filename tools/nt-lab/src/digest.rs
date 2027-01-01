use std::collections::HashMap;

const LEVELS: [&str; 3] = ["ERROR", "WARN", "INFO"];
const SHOWN: usize = 60;

struct Kind<'a> {
    first: &'a str,
    count: usize,
    place: usize,
}

/// The line without its time, when it is one of a log.
fn entry(line: &str) -> Option<&str> {
    let (time, rest) = line.split_once(char::is_whitespace)?;
    let rest = rest.trim_start();
    let is_entry = time.ends_with('Z') && LEVELS.iter().any(|level| rest.starts_with(level));
    is_entry.then_some(rest)
}

/// What lines have in common that differ only in numbers.
fn kind(line: &str) -> String {
    let mut kind = String::with_capacity(line.len());
    let mut letters = line.chars().peekable();
    let mut before = ' ';
    while let Some(letter) = letters.next() {
        if letter.is_ascii_digit() && !before.is_alphanumeric() {
            while letters.next_if(char::is_ascii_alphanumeric).is_some() {}
            kind.push('#');
        } else {
            kind.push(letter);
        }
        before = letter;
    }
    kind
}

pub(crate) fn print(log: &str) {
    let mut kinds: HashMap<String, Kind<'_>> = HashMap::new();
    for (place, line) in log.lines().filter_map(entry).enumerate() {
        kinds
            .entry(kind(line))
            .or_insert(Kind {
                first: line,
                count: 0,
                place,
            })
            .count += 1;
    }
    let mut kinds: Vec<_> = kinds.into_values().collect();
    kinds.sort_by_key(|kind| kind.place);
    if kinds.is_empty() {
        println!("nothing was lacking");
    }
    for Kind { first, count, .. } in kinds.iter().take(SHOWN) {
        println!("{count:>6}x {first}");
    }
    if let Some(more) = kinds.len().checked_sub(SHOWN).filter(|more| *more > 0) {
        println!("and {more} other kinds of lines");
    }
}
