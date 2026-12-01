#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub(crate) old: String,
    pub(crate) new: String,
    pub(crate) extent: Extent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Extent {
    Once,
    Through(String),
    Everywhere,
}

impl Edit {
    #[must_use]
    pub fn new(old: impl Into<String>, new: impl Into<String>) -> Edit {
        Edit {
            old: unix_lines(old.into()),
            new: unix_lines(new.into()),
            extent: Extent::Once,
        }
    }

    #[must_use]
    pub fn through(self, end: impl Into<String>) -> Edit {
        Edit {
            extent: Extent::Through(unix_lines(end.into())),
            ..self
        }
    }

    #[must_use]
    pub fn everywhere(self) -> Edit {
        Edit {
            extent: Extent::Everywhere,
            ..self
        }
    }
}

pub(crate) fn subject(index: usize, count: usize) -> String {
    match count {
        1 => "the edit".to_owned(),
        _ => format!("edit {}", index + 1),
    }
}

pub(crate) fn owner(index: usize, count: usize) -> String {
    let subject = subject(index, count);
    let mut characters = subject.chars();
    let initial = characters.next().map(|first| first.to_ascii_uppercase());
    format!("{}{}'s ", initial.unwrap_or_default(), characters.as_str())
}

fn unix_lines(text: String) -> String {
    match text.contains('\r') {
        true => text.replace("\r\n", "\n"),
        false => text,
    }
}
