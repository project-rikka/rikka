use crate::diff::DiffHunk;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Eol {
    #[default]
    Lf,
    Crlf,
}

impl Eol {
    pub(crate) fn detect(text: &str) -> Eol {
        match text
            .match_indices('\n')
            .all(|(at, _)| at > 0 && text.as_bytes()[at - 1] == b'\r')
        {
            true if text.contains('\n') => Eol::Crlf,
            _ => Eol::Lf,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Returns {
    returned: Vec<bool>,
}

impl Returns {
    pub(crate) fn strip<'a>(lines: impl Iterator<Item = &'a str>) -> (Vec<&'a str>, Returns) {
        let mut returns = Returns::default();
        let stripped = lines
            .map(|line| {
                let stripped = line.strip_suffix('\r');
                returns.returned.push(stripped.is_some());
                stripped.unwrap_or(line)
            })
            .collect();
        (stripped, returns)
    }

    pub(crate) fn carried(&self, hunks: &[DiffHunk]) -> Returns {
        let returned = |line: usize| self.returned.get(line).copied().unwrap_or(false);
        let mut carried = Returns::default();
        let mut base = 0;
        for hunk in hunks {
            carried
                .returned
                .extend((base..hunk.base.start).map(returned));
            carried
                .returned
                .extend((0..hunk.side.len()).map(|nth| match hunk.base.len() {
                    0 => returned(hunk.base.start.saturating_sub(1)),
                    count => returned(hunk.base.start + nth.min(count - 1)),
                }));
            base = hunk.base.end;
        }
        carried
            .returned
            .extend((base..self.returned.len()).map(returned));
        carried
    }

    pub(crate) fn join(&self, lines: &[&str], newline: bool) -> String {
        let mut joined = String::with_capacity(lines.iter().map(|line| line.len() + 2).sum());
        for (index, line) in lines.iter().enumerate() {
            joined.push_str(line);
            if self.returned[index] {
                joined.push('\r');
            }
            if newline || index + 1 < lines.len() {
                joined.push('\n');
            }
        }
        joined
    }
}
