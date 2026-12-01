use crate::body::Body;
use crate::error::{Error, Result};
use crate::matching::Replacement;

pub(crate) fn order(
    path: &str,
    body: &Body<'_>,
    mut replacements: Vec<Replacement>,
) -> Result<Vec<Replacement>> {
    replacements.sort_by_key(|replacement| (replacement.span.start, replacement.edit));
    for pair in replacements.windows(2) {
        let (earlier, later) = (&pair[0], &pair[1]);
        if later.span.start < earlier.span.end {
            let (one, two) = (
                earlier.edit.min(later.edit) + 1,
                earlier.edit.max(later.edit) + 1,
            );
            return Err(Error::Overlap {
                path: path.to_owned(),
                report: format!(
                    "Edits {one} and {two} both change line {}. Every old_string is matched against the file before the call, so join them into one edit.",
                    body.line_of(later.span.start) + 1
                ),
            });
        }
    }
    Ok(replacements)
}

pub(crate) fn apply(body: &Body<'_>, replacements: &[Replacement]) -> String {
    let source = body.text();
    let mut text = String::with_capacity(source.len());
    let mut at = 0;
    for replacement in replacements {
        text.push_str(&source[at..replacement.span.start]);
        text.push_str(&replacement.text);
        at = replacement.span.end;
    }
    text.push_str(&source[at..]);
    text
}
