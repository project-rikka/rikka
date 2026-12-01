use std::borrow::Cow;

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum Indent {
    #[default]
    Same,
    Deeper(String),
    Shallower(String),
}

impl Indent {
    pub(crate) fn between(written: &str, found: &str) -> Option<Indent> {
        let mut seen: Option<Indent> = None;
        for (written, found) in written.split('\n').zip(found.split('\n')) {
            if written.trim().is_empty() || found.trim().is_empty() {
                continue;
            }
            let (ours, theirs) = (leading(written), leading(found));
            let indent = match (theirs.strip_suffix(ours), ours.strip_suffix(theirs)) {
                (Some(""), _) => Indent::Same,
                (Some(extra), _) => Indent::Deeper(extra.to_owned()),
                (None, Some(less)) => Indent::Shallower(less.to_owned()),
                (None, None) => return None,
            };
            match &seen {
                None => seen = Some(indent),
                Some(kept) if *kept == indent => {}
                Some(_) => return None,
            }
        }
        Some(seen.unwrap_or_default())
    }

    pub(crate) fn apply<'a>(&self, line: &'a str) -> Cow<'a, str> {
        if line.trim().is_empty() {
            return Cow::Borrowed(line);
        }
        match self {
            Indent::Same => Cow::Borrowed(line),
            Indent::Deeper(extra) => Cow::Owned(format!("{extra}{line}")),
            Indent::Shallower(less) => Cow::Borrowed(
                line.strip_prefix(less.as_str())
                    .unwrap_or(line.trim_start()),
            ),
        }
    }

    pub(crate) fn reindent(&self, text: &str) -> String {
        match self {
            Indent::Same => text.to_owned(),
            _ => text
                .split('\n')
                .map(|line| self.apply(line))
                .collect::<Vec<_>>()
                .join("\n"),
        }
    }
}

fn leading(line: &str) -> &str {
    &line[..line.len() - line.trim_start().len()]
}
