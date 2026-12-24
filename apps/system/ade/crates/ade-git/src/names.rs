const BEFORE: &str = "a/";
const AFTER: &str = "b/";
const QUOTE: char = '"';

pub(crate) fn changed(names: &str) -> Option<(String, String)> {
    let (before, after) = match names.starts_with(QUOTE) {
        true => {
            let (before, rest) = unquoted(names)?;
            (before, written(rest.strip_prefix(' ')?))
        }
        false => {
            let at = boundary(names)?;
            (names[..at].to_owned(), written(&names[at + 1..]))
        }
    };
    Some((
        before.strip_prefix(BEFORE)?.to_owned(),
        after.strip_prefix(AFTER)?.to_owned(),
    ))
}

pub(crate) fn written(name: &str) -> String {
    match unquoted(name) {
        Some((name, "")) => name,
        _ => name.to_owned(),
    }
}

fn boundary(names: &str) -> Option<usize> {
    let middle = names.len() / 2;
    let halves = names
        .get(..middle)
        .zip(names.get(middle..))
        .and_then(|(before, after)| {
            before
                .strip_prefix(BEFORE)
                .zip(after.strip_prefix(' ')?.strip_prefix(AFTER))
        });
    match halves {
        Some((before, after)) if before == after => Some(middle),
        _ => names.rfind(" \"b/").or_else(|| names.rfind(" b/")),
    }
}

fn unquoted(text: &str) -> Option<(String, &str)> {
    let mut rest = text.strip_prefix(QUOTE)?;
    let mut name = Vec::new();
    loop {
        let at = rest.find([QUOTE, '\\'])?;
        name.extend_from_slice(&rest.as_bytes()[..at]);
        let (mark, after) = rest[at..].split_at(1);
        if mark == "\"" {
            return Some((String::from_utf8_lossy(&name).into_owned(), after));
        }
        let (byte, length) = escaped(after)?;
        name.push(byte);
        rest = &after[length..];
    }
}

fn escaped(after: &str) -> Option<(u8, usize)> {
    let byte = match after.bytes().next()? {
        b'a' => 0x07,
        b'b' => 0x08,
        b't' => b'\t',
        b'n' => b'\n',
        b'v' => 0x0b,
        b'f' => 0x0c,
        b'r' => b'\r',
        literal @ (b'"' | b'\\') => literal,
        b'0'..=b'3' => return Some((u8::from_str_radix(after.get(..3)?, 8).ok()?, 3)),
        _ => return None,
    };
    Some((byte, 1))
}
