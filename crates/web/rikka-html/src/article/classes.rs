const LONGEST_WORD: usize = 15;

const ENDINGS: &[&str] = &[
    "ad",
    "ads",
    "adsbygoogle",
    "advert",
    "advertisement",
    "advertising",
    "adverts",
    "backlinks",
    "breadcrumb",
    "breadcrumbs",
    "catlinks",
    "consent",
    "cookie",
    "cookies",
    "drawer",
    "editsection",
    "feedback",
    "footer",
    "gdpr",
    "gutter",
    "headerlink",
    "lineno",
    "linenos",
    "linenumber",
    "linenumbers",
    "masthead",
    "menu",
    "modal",
    "nav",
    "navbar",
    "navbox",
    "navigation",
    "newsletter",
    "noprint",
    "offcanvas",
    "outbrain",
    "pager",
    "pagination",
    "permalink",
    "popup",
    "printfooter",
    "promo",
    "promoted",
    "promotion",
    "recirc",
    "recommendations",
    "recommended",
    "related",
    "share",
    "sharing",
    "sidebar",
    "sidenav",
    "signup",
    "skiplink",
    "social",
    "socials",
    "sponsor",
    "sponsored",
    "sponsors",
    "subscribe",
    "taboola",
    "toast",
    "toolbar",
    "tooltip",
];
const BEGINNINGS: &[&str] = &[
    "ad",
    "ads",
    "advert",
    "advertisement",
    "breadcrumb",
    "breadcrumbs",
    "cookie",
    "cookies",
    "gdpr",
    "newsletter",
    "outbrain",
    "share",
    "skip",
    "sponsor",
    "sponsored",
    "taboola",
];
const UNSEEN: &[&str] = &[
    "hideme",
    "sr-only",
    "visually-hidden",
    "visuallyhidden",
    "screen-reader-text",
];
const STATES: &[&str] = &[
    "bg", "border", "bottom", "close", "col", "gap", "grid", "h", "has", "hide", "is", "js",
    "left", "m", "max", "mb", "min", "ml", "mr", "mt", "mx", "my", "no", "open", "p", "pb", "pl",
    "pr", "pt", "px", "py", "right", "show", "text", "toggle", "top", "w", "with", "without", "z",
];

pub(super) fn are_noise(names: &str) -> bool {
    names.split_ascii_whitespace().any(is_noise)
}

fn is_noise(class: &str) -> bool {
    if UNSEEN.contains(&class) {
        return true;
    }
    if class
        .bytes()
        .any(|byte| matches!(byte, b':' | b'[' | b'(' | b'/'))
    {
        return false;
    }
    let class = class.trim_matches(|character: char| !character.is_ascii_alphabetic());
    if class.is_empty() {
        return false;
    }
    let first = &class[..first_word(class.as_bytes())];
    if first.len() == class.len() {
        return is_listed(first, ENDINGS);
    }
    let last = &class[last_word(class.as_bytes())..];
    !is_listed(first, STATES) && (is_listed(last, ENDINGS) || is_listed(first, BEGINNINGS))
}

fn is_listed(word: &str, listed: &[&str]) -> bool {
    if word.len() > LONGEST_WORD {
        return false;
    }
    match word.bytes().any(|byte| byte.is_ascii_uppercase()) {
        true => listed
            .binary_search(&word.to_ascii_lowercase().as_str())
            .is_ok(),
        false => listed.binary_search(&word).is_ok(),
    }
}

fn first_word(class: &[u8]) -> usize {
    (1..class.len())
        .find(|&at| begins_word(class, at) || !class[at].is_ascii_alphabetic())
        .unwrap_or(class.len())
}

fn last_word(class: &[u8]) -> usize {
    (1..class.len())
        .rev()
        .find(|&at| begins_word(class, at))
        .unwrap_or(0)
}

fn begins_word(class: &[u8], at: usize) -> bool {
    let (before, byte) = (class[at - 1], class[at]);
    byte.is_ascii_alphabetic()
        && (!before.is_ascii_alphabetic()
            || (byte.is_ascii_uppercase() && before.is_ascii_lowercase()))
}
