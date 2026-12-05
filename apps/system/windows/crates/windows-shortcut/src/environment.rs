use std::collections::HashMap;

pub(crate) struct Expanded {
    pub text: String,
    pub complete: bool,
}

pub(crate) fn expand(text: &str, environment: &HashMap<String, String>) -> Expanded {
    let mut out = String::with_capacity(text.len());
    let mut complete = true;
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find('%') else {
            out.push_str(&rest[start..]);
            rest = "";
            break;
        };
        let name = &after[..end];
        match lookup(environment, name) {
            Some(value) if !name.is_empty() => out.push_str(value),
            _ => {
                out.push('%');
                out.push_str(name);
                out.push('%');
                complete &= name.is_empty();
            }
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    Expanded {
        text: out,
        complete,
    }
}

fn lookup<'a>(environment: &'a HashMap<String, String>, name: &str) -> Option<&'a str> {
    environment
        .get(name)
        .or_else(|| {
            environment
                .iter()
                .find(|(key, _)| key.eq_ignore_ascii_case(name))
                .map(|(_, value)| value)
        })
        .map(String::as_str)
}
