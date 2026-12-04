use std::collections::HashMap;
use std::hint::black_box;
use std::ops::RangeInclusive;

use rikka_text_unicode::{
    canonical_decomposition, combining_class, decompose, general_category,
    indic_positional_category, indic_syllabic_category, joining_group, mirroring_glyph, nfkd,
    paired_bracket, properties, script, script_extensions,
};

const UNICODE_DATA: &str = include_str!("../ucd/UnicodeData.txt");
const SCRIPTS: &str = include_str!("../ucd/Scripts.txt");
const ALIASES: &str = include_str!("../ucd/PropertyValueAliases.txt");
const CODE_SPACE: usize = 0x11_0000;
const UNASSIGNED: &str = "Cn";
const UNKNOWN_SCRIPT: &str = "Zzzz";

fn characters() -> impl Iterator<Item = char> {
    (0..CODE_SPACE as u32).filter_map(char::from_u32)
}

fn records(text: &str) -> impl Iterator<Item = Vec<&str>> {
    text.lines()
        .map(|line| line.split('#').next().unwrap_or_default())
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.split(';').map(str::trim).collect())
}

fn hex(text: &str) -> usize {
    usize::from_str_radix(text, 16).unwrap_or_else(|_| panic!("invalid code point `{text}`"))
}

fn range(field: &str) -> RangeInclusive<usize> {
    match field.split_once("..") {
        Some((first, last)) => hex(first)..=hex(last),
        None => hex(field)..=hex(field),
    }
}

fn aliases(property: &str) -> impl Iterator<Item = (&'static str, &'static str)> {
    records(ALIASES)
        .filter(move |fields| fields[0] == property)
        .map(|fields| (fields[1], fields[2]))
}

#[test]
fn every_table_answers_every_code_point() {
    for character in characters() {
        let found = properties(character);
        black_box((
            found.general_category(),
            found.script(),
            found.bidi_class(),
            found.line_break_class(),
            found.grapheme_cluster_break(),
            found.word_break(),
            found.east_asian_width(),
            found.indic_conjunct_break(),
            found.joining_type(),
            found.bracket_type(),
            found.combining_class(),
        ));
        black_box((
            decompose(character),
            canonical_decomposition(character).count(),
            indic_syllabic_category(character),
            indic_positional_category(character),
            joining_group(character),
            script_extensions(character),
            mirroring_glyph(character),
            paired_bracket(character),
        ));
        let mut text = [0; 4];
        black_box(nfkd(character.encode_utf8(&mut text)).len());
    }
}

#[test]
fn category_combining_class_and_script_follow_the_unicode_data_files() {
    let mut category = vec![UNASSIGNED; CODE_SPACE];
    let mut combining = vec![0u8; CODE_SPACE];
    let mut first = None;
    for fields in records(UNICODE_DATA) {
        let codepoint = hex(fields[0]);
        if fields[1].ends_with(", First>") {
            first = Some(codepoint);
            continue;
        }
        let start = match fields[1].ends_with(", Last>") {
            true => first.take().expect("range end without a start"),
            false => codepoint,
        };
        for at in start..=codepoint {
            category[at] = fields[2];
            combining[at] = fields[3].parse().expect("combining class is a number");
        }
    }
    let script_codes: HashMap<&str, &str> =
        aliases("sc").map(|(code, name)| (name, code)).collect();
    let mut scripts = vec![UNKNOWN_SCRIPT; CODE_SPACE];
    for fields in records(SCRIPTS) {
        let code = script_codes[fields[1]];
        for at in range(fields[0]) {
            scripts[at] = code;
        }
    }
    let category_names: HashMap<&str, String> = aliases("gc")
        .map(|(short, long)| (short, long.replace('_', "")))
        .collect();

    for character in characters() {
        let at = character as usize;
        assert_eq!(
            format!("{:?}", general_category(character)),
            category_names[category[at]],
            "general category of U+{at:04X}"
        );
        assert_eq!(
            combining_class(character),
            combining[at],
            "combining class of U+{at:04X}"
        );
        assert_eq!(
            script(character).code(),
            scripts[at],
            "script of U+{at:04X}"
        );
    }
}
