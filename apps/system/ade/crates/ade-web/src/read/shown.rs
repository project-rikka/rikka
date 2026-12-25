use super::page::brief;

const DEEPEST: usize = 6;
const LEAST_SHARE: usize = 4;

/// How much of a page is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Room {
    /// The longest page shown whole, in bytes.
    pub whole: usize,
    /// How much of a longer page's start is shown, in bytes.
    pub start: usize,
    /// The most headings listed of a longer page.
    pub headings: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shown {
    Whole(String),
    Start {
        text: String,
        bytes: usize,
        lines: usize,
        outline: Outline,
    },
}

/// The headings of a page, down to the depth that fits.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outline {
    pub headings: Vec<Heading>,
    /// How many more headings of the same depth the page has.
    pub omitted: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heading {
    pub line: usize,
    pub text: String,
}

impl Shown {
    pub(super) fn markdown(text: String, room: Room) -> Shown {
        let outline = match text.len() > room.whole {
            true => Outline::new(headings(&text), room.headings),
            false => Outline::default(),
        };
        Shown::new(text, room, outline)
    }

    pub(super) fn plain(text: String, room: Room) -> Shown {
        Shown::new(text, room, Outline::default())
    }

    fn new(text: String, room: Room, outline: Outline) -> Shown {
        if text.len() <= room.whole {
            return Shown::Whole(text);
        }
        Shown::Start {
            bytes: text.len(),
            lines: text.lines().count(),
            outline,
            text: start(&text, room.start).to_owned(),
        }
    }
}

impl Outline {
    fn new(found: Vec<(usize, Heading)>, most: usize) -> Outline {
        let down_to = |depth: usize| found.iter().filter(|(level, _)| *level <= depth).count();
        let fitting = (0..=DEEPEST)
            .rev()
            .find(|depth| down_to(*depth) <= most)
            .unwrap_or_default();
        let depth = match down_to(fitting) * LEAST_SHARE < most {
            true => fitting + 1,
            false => fitting,
        };
        let omitted = down_to(depth).saturating_sub(most);
        Outline {
            headings: found
                .into_iter()
                .filter(|(level, _)| *level <= depth)
                .map(|(_, heading)| heading)
                .take(most)
                .collect(),
            omitted,
        }
    }
}

fn start(text: &str, room: usize) -> &str {
    let end = text.floor_char_boundary(room);
    let end = text[..end].rfind('\n').filter(|at| *at > 0).unwrap_or(end);
    text[..end].trim_end()
}

fn headings(text: &str) -> Vec<(usize, Heading)> {
    let mut found: Vec<(usize, Heading)> = Vec::new();
    let mut fence: Option<&str> = None;
    for (index, line) in text.lines().enumerate() {
        let ticks = &line[..line.len() - line.trim_start_matches('`').len()];
        match fence {
            Some(open) => {
                if ticks.len() >= open.len() && line == ticks {
                    fence = None;
                }
                continue;
            }
            None if ticks.len() >= 3 => {
                fence = Some(ticks);
                continue;
            }
            None => {}
        }
        let level = line.len() - line.trim_start_matches('#').len();
        if (1..=DEEPEST).contains(&level) && line[level..].starts_with(' ') {
            found.push((
                level,
                Heading {
                    line: index + 1,
                    text: brief(line),
                },
            ));
        }
    }
    found
}
