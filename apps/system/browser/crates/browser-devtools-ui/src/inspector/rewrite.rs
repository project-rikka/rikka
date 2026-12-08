use browser_devtools::Declaration;

fn range(text: &str, offsets: [usize; 2]) -> Option<std::ops::Range<usize>> {
    let start = char_to_byte(text, offsets[0])?;
    let end = char_to_byte(text, offsets[1])?;
    (start <= end).then_some(start..end)
}

fn char_to_byte(text: &str, index: usize) -> Option<usize> {
    let mut units = 0;
    for (byte, character) in text.char_indices() {
        if units >= index {
            return Some(byte);
        }
        units += character.len_utf16();
    }
    (units >= index).then_some(text.len())
}

fn declaration_text(name: &str, value: &str, important: bool) -> String {
    match important {
        true => format!("{name}: {value} !important;"),
        false => format!("{name}: {value};"),
    }
}

fn indentation(text: &str) -> String {
    text.lines()
        .find(|line| !line.trim().is_empty())
        .map(|line| line[..line.len() - line.trim_start().len()].to_owned())
        .filter(|indent| !indent.is_empty())
        .unwrap_or_default()
}

pub(crate) fn set(
    text: &str,
    declaration: &Declaration,
    name: &str,
    value: &str,
    important: bool,
) -> Option<String> {
    let offsets = declaration.comment_offsets.or(declaration.offsets)?;
    let span = range(text, offsets)?;
    let mut rewritten = text.to_owned();
    rewritten.replace_range(span, &declaration_text(name, value, important));
    Some(rewritten)
}

pub(crate) fn remove(text: &str, declaration: &Declaration) -> Option<String> {
    let offsets = declaration.comment_offsets.or(declaration.offsets)?;
    let span = range(text, offsets)?;
    let mut end = span.end;
    while text[end..].starts_with([' ', '\t']) {
        end += 1;
    }
    if text[end..].starts_with('\n') {
        end += 1;
    }
    let mut rewritten = text.to_owned();
    rewritten.replace_range(span.start..end, "");
    Some(rewritten)
}

pub(crate) fn toggle(text: &str, declaration: &Declaration, enable: bool) -> Option<String> {
    let mut rewritten = text.to_owned();
    match (enable, declaration.comment_offsets) {
        (true, Some(comment)) => {
            let span = range(text, comment)?;
            let inner = text[span.clone()]
                .trim()
                .trim_start_matches("/*")
                .trim_end_matches("*/")
                .trim()
                .to_owned();
            rewritten.replace_range(span, &inner);
        }
        (false, None) => {
            let span = range(text, declaration.offsets?)?;
            let mut inner = text[span.clone()].trim().to_owned();
            if !inner.ends_with(';') {
                inner.push(';');
            }
            rewritten.replace_range(span, &format!("/* {inner} */"));
        }
        _ => return None,
    }
    Some(rewritten)
}

pub(crate) fn add(text: &str, name: &str, value: &str) -> String {
    let indent = match indentation(text) {
        indent if indent.is_empty() && text.contains('\n') => "  ".to_owned(),
        indent => indent,
    };
    let trimmed = text.trim_end();
    let mut rewritten = trimmed.to_owned();
    if !trimmed.is_empty()
        && !trimmed.ends_with(';')
        && !trimmed.ends_with("*/")
        && !trimmed.ends_with('{')
    {
        rewritten.push(';');
    }
    let added = declaration_text(name, value, false);
    match text.contains('\n') || trimmed.is_empty() && !indent.is_empty() {
        true => {
            rewritten.push('\n');
            rewritten.push_str(&indent);
            rewritten.push_str(&added);
            rewritten.push('\n');
        }
        false => {
            if !rewritten.is_empty() {
                rewritten.push(' ');
            }
            rewritten.push_str(&added);
        }
    }
    rewritten
}

pub(crate) fn split_value(input: &str) -> (String, bool) {
    let trimmed = input.trim().trim_end_matches(';').trim();
    match trimmed.strip_suffix("!important") {
        Some(value) => (value.trim().to_owned(), true),
        None => (trimmed.to_owned(), false),
    }
}
