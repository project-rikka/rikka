pub(crate) fn matches_entry(pattern: &str, entry: &str) -> bool {
    let entry = entry.replace('\\', "/");
    let subject = if pattern.contains('/') {
        entry.as_str()
    } else {
        entry.rsplit('/').next().unwrap_or(&entry)
    };
    matches(pattern, subject)
}

fn matches(pattern: &str, subject: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().flat_map(char::to_lowercase).collect();
    let subject: Vec<char> = subject.chars().flat_map(char::to_lowercase).collect();
    let (mut at, mut next) = (0, 0);
    let mut backtrack: Option<(usize, usize)> = None;
    while next < subject.len() {
        match pattern.get(at) {
            Some('*') => {
                backtrack = Some((at, next));
                at += 1;
            }
            Some(&wanted) if wanted == '?' || wanted == subject[next] => {
                at += 1;
                next += 1;
            }
            _ => match backtrack {
                Some((star, consumed)) => {
                    at = star + 1;
                    next = consumed + 1;
                    backtrack = Some((star, consumed + 1));
                }
                None => return false,
            },
        }
    }
    pattern[at..].iter().all(|&rest| rest == '*')
}
