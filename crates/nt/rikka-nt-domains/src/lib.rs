//! Domain names with letters of any script, in the forms Windows gives them.

use idna::AsciiDenyList;
use idna::uts46::{DnsLength, Hyphens, Uts46};

const ENCODED: &str = "xn--";

/// The name is no domain name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Invalid;

/// What of a name is refused.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rules {
    /// Only letters, digits and hyphens are right among the plain letters.
    pub is_strict: bool,
}

impl Rules {
    fn denied(self) -> AsciiDenyList {
        if self.is_strict {
            AsciiDenyList::STD3
        } else {
            AsciiDenyList::EMPTY
        }
    }
}

fn is_separator(letter: char) -> bool {
    matches!(letter, '.' | '\u{3002}' | '\u{ff0e}' | '\u{ff61}')
}

fn is_encoded(label: &str) -> bool {
    let start = label.get(..ENCODED.len());
    start.is_some_and(|start| start.eq_ignore_ascii_case(ENCODED))
}

fn prepare_letters(label: &str) -> String {
    const ZERO_WIDTH_JOINERS: [char; 2] = ['\u{200c}', '\u{200d}'];
    let letters = label
        .chars()
        .filter(|letter| !ZERO_WIDTH_JOINERS.contains(letter));
    let mut prepared = String::with_capacity(label.len());
    for letter in letters {
        match letter {
            'ß' | 'ẞ' => prepared.push_str("ss"),
            'ς' => prepared.push('σ'),
            letter => prepared.push(letter),
        }
    }
    prepared
}

fn check(name: &str, rules: Rules) -> Result<(), Invalid> {
    let checked = Uts46::new().to_ascii(
        name.as_bytes(),
        rules.denied(),
        Hyphens::Allow,
        DnsLength::VerifyAllowRootDot,
    );
    checked.map(drop).map_err(|_| Invalid)
}

fn convert(
    name: &[u16],
    rules: Rules,
    convert_label: impl Fn(&str) -> Result<String, Invalid>,
) -> Result<Vec<u16>, Invalid> {
    let name = String::from_utf16(name).map_err(|_| Invalid)?;
    check(
        &name
            .split(is_separator)
            .map(prepare_letters)
            .collect::<Vec<_>>()
            .join("."),
        rules,
    )?;
    let labels = name.split(is_separator).map(convert_label);
    let labels = labels.collect::<Result<Vec<_>, _>>()?;
    Ok(labels.join(".").encode_utf16().collect())
}

fn show(label: &str, rules: Rules) -> Result<String, Invalid> {
    let uts46 = Uts46::new();
    let (shown, checked) = uts46.to_unicode(label.as_bytes(), rules.denied(), Hyphens::Allow);
    checked.map(|()| shown.into_owned()).map_err(|_| Invalid)
}

/// Folds the letters of a name, as `RtlIdnToNameprepUnicode` does. Labels that
/// are encoded stay so.
///
/// # Errors
///
/// Fails if the name is no domain name.
pub fn prepare(name: &[u16], rules: Rules) -> Result<Vec<u16>, Invalid> {
    convert(name, rules, |label| {
        if label.is_ascii() {
            Ok(label.to_owned())
        } else {
            show(&prepare_letters(label), rules)
        }
    })
}

/// Decodes the encoded labels of a name, as `RtlIdnToUnicode` does.
///
/// # Errors
///
/// Fails if the name is no domain name.
pub fn decode(name: &[u16], rules: Rules) -> Result<Vec<u16>, Invalid> {
    convert(name, rules, |label| {
        if is_encoded(label) {
            show(label, rules)
        } else {
            Ok(label.to_owned())
        }
    })
}
