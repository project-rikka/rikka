const OPENING: &str = "\x1b[200~";
const CLOSING: &str = "\x1b[201~";

pub(crate) fn typed(text: &str) -> String {
    let mut typed = String::with_capacity(text.len());
    let mut after_return = false;
    for character in text.chars() {
        let ends_pair = after_return && character == '\n';
        after_return = character == '\r';
        match character {
            '\n' if ends_pair => {}
            '\n' | '\r' => typed.push('\r'),
            '\t' => typed.push('\t'),
            control if control.is_control() => {}
            other => typed.push(other),
        }
    }
    typed
}

pub(crate) fn bracketed(text: &str) -> String {
    let mut pasted = String::with_capacity(OPENING.len() + text.len() + CLOSING.len());
    pasted.push_str(OPENING);
    pasted.extend(
        text.chars().filter(|&character| {
            matches!(character, '\t' | '\n' | '\r') || !character.is_control()
        }),
    );
    pasted.push_str(CLOSING);
    pasted
}
