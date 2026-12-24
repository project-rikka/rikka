use std::time::Duration;

use rikka_syntax::{Language, Parsed};
use rikka_test_property::{Property, Source};
use rikka_text_document::Content;
use rikka_theme::Theme;

const PLENTY: Duration = Duration::from_secs(5);

const PIECES: [&str; 16] = [
    "fn main() {",
    "}",
    "\n",
    "```rust\n",
    "```\n",
    "\"",
    "'",
    "/*",
    "*/",
    "<div class=\"a\">",
    "</div>",
    "# title\n",
    "日本",
    "👩‍👧",
    "=> ",
    "- key: [1, 2",
];

#[derive(Clone, Debug)]
enum Edit {
    Type {
        at: usize,
        text: String,
    },
    Replace {
        from: usize,
        to: usize,
        text: String,
    },
    Undo,
    Redo,
}

fn text(source: &mut Source) -> String {
    source.text_of(&PIECES, 0..=6)
}

fn edit(source: &mut Source) -> Edit {
    match source.below(6) {
        0 => Edit::Undo,
        1 => Edit::Redo,
        2 | 3 => Edit::Type {
            at: source.below(200),
            text: text(source),
        },
        _ => Edit::Replace {
            from: source.below(200),
            to: source.below(200),
            text: text(source),
        },
    }
}

fn within(content: &Content, at: usize) -> usize {
    content.text().floor_char_boundary(at)
}

fn apply(content: &mut Content, edit: Edit) {
    match edit {
        Edit::Type { at, text } => {
            content.place_caret(within(content, at), false);
            content.insert_str(&text);
        }
        Edit::Replace { from, to, text } => {
            content.place_caret(within(content, from), false);
            content.place_caret(within(content, to), true);
            content.insert_str(&text);
        }
        Edit::Undo => {
            content.undo();
        }
        Edit::Redo => {
            content.redo();
        }
    }
}

#[test]
fn any_edits_keep_the_colours_within_the_text() {
    let languages: Vec<Language> = Language::all().collect();
    let colors = Theme::dark().syntax();
    Property::new().cases(512).check(
        |source| {
            (
                source.below(languages.len()),
                text(source),
                source.vec(1..=6, edit),
            )
        },
        |(language, text, edits)| {
            let mut parsed = Parsed::new(languages[language]).expect("queries compile");
            let mut content = Content::new(&text);
            for edit in edits {
                apply(&mut content, edit);
                assert!(parsed.read(&content, 0..0, PLENTY));
                let text = content.text();
                let mut at = 0;
                for span in parsed.spans(&content, 0..content.len(), colors) {
                    assert!(span.range.start >= at, "{span:?} overlaps {at}");
                    assert!(text.is_char_boundary(span.range.start), "{span:?}");
                    assert!(text.is_char_boundary(span.range.end), "{span:?}");
                    at = span.range.end;
                }
                assert!(at <= text.len());
                let caret = content.len() / 2;
                let _ = parsed.token_at(&content, caret);
                let _ = parsed.lexicon(&content, within(&content, caret));
            }
        },
    );
}

#[test]
fn deeply_nested_text_is_coloured() {
    const DEPTH: usize = 4000;
    let colors = Theme::dark().syntax();
    for language in Language::all() {
        for piece in ["[", "(", "{", "{\"a\":", "<a>", "> ", "!", "a.b("] {
            let content = Content::new(&piece.repeat(DEPTH));
            let mut parsed = Parsed::new(language).expect("queries compile");
            let _ = parsed.read(&content, 0..0, PLENTY);
            let end = content.len();
            let _ = parsed.spans(&content, end - DEPTH..end, colors);
            let _ = parsed.token_at(&content, end);
            let _ = parsed.lexicon(&content, end);
        }
    }
}
