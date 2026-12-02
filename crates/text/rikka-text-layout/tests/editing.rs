use crate::support::{assert_close, layout_text, params, wrapped};
use rikka_text_layout::{Affinity, Movement, Wrap, next_grapheme_boundary};
use rikka_text_layout::{WordRule, next_word_boundary, previous_word_boundary, word_range_at};

const MIXED: &str = "abc \u{5D0}\u{5D1}\u{5D2} def";
const HEBREW_WITH_LATIN: &str = "\u{5D0}\u{5D1}\u{5D2} abc \u{5D3}\u{5D4}\u{5D5}";
const HEBREW_WITH_NUMBER: &str = "\u{5E9}\u{5E0}\u{5EA} 2024 \u{5D8}\u{5D5}\u{5D1}\u{5D4}";

fn boundaries(text: &str) -> Vec<usize> {
    let mut boundaries: Vec<usize> = text_unicode_boundaries(text);
    boundaries.push(text.len());
    boundaries
}

fn text_unicode_boundaries(text: &str) -> Vec<usize> {
    let mut at = 0;
    let mut starts = Vec::new();
    while at < text.len() {
        starts.push(at);
        at = next_grapheme_boundary(text, at);
    }
    starts
}

#[test]
fn selection_gives_one_rect_per_row() {
    let layout = layout_text("first second third", &wrapped(60.0, Wrap::Word));
    let mut rects = Vec::new();
    layout.selection_rects(2..15, &mut rects);
    assert_eq!(rects.len(), layout.rows().len());
    for (rect, row) in rects.iter().zip(layout.rows()) {
        assert_close(rect.y, row.top(), "row top");
        assert_close(rect.height, row.height(), "row height");
    }
}

#[test]
fn visual_steps_visit_every_position() {
    for text in [MIXED, HEBREW_WITH_LATIN, HEBREW_WITH_NUMBER] {
        let layout = layout_text(text, &params());
        let row = &layout.rows()[0];
        let leftmost = layout.hit(row.left() - 10.0, 1.0);
        assert_close(
            layout.caret(leftmost).x,
            row.left(),
            "starts at the left edge",
        );
        let mut cursor = leftmost;
        let mut xs = vec![layout.caret(cursor).x];
        while let Some(next) = layout.visual_step(cursor, Movement::Right) {
            cursor = next;
            xs.push(layout.caret(cursor).x);
        }
        let graphemes = boundaries(text).len() - 1;
        assert_eq!(xs.len(), graphemes + 1, "{text:?}: {xs:?}");
        assert!(
            xs.windows(2).all(|pair| pair[0] < pair[1]),
            "{text:?}: {xs:?}"
        );
        assert_close(*xs.last().unwrap(), row.right(), "ends at the right edge");
        let mut steps = 0;
        while let Some(previous) = layout.visual_step(cursor, Movement::Left) {
            cursor = previous;
            steps += 1;
        }
        assert_eq!(steps, graphemes);
        assert_close(layout.caret(cursor).x, row.left(), "back at the left edge");
    }
}

fn marked(stops: &str) -> (String, Vec<usize>) {
    let mut text = String::new();
    let mut marks = Vec::new();
    for piece in stops.split_inclusive('|') {
        match piece.strip_suffix('|') {
            Some(piece) => {
                text.push_str(piece);
                marks.push(text.len());
            }
            None => text.push_str(piece),
        }
    }
    (text, marks)
}

#[test]
fn word_steps_follow_their_rule() {
    let table = [
        (WordRule::Prose, "can't |stop|", "|can't |stop"),
        (
            WordRule::Prose,
            "foo.bar|(|x|) |-> |y|",
            "|foo.bar|(|x|) |-> |y",
        ),
        (WordRule::Prose, "f|(|1,2|)|", "|f|(|1,2|)"),
        (
            WordRule::Prose,
            "日本語|の|テキスト|を|書く|",
            "|日本語|の|テキスト|を|書く",
        ),
        (
            WordRule::Prose,
            "ラーメン|、|うまい|",
            "|ラーメン|、|うまい",
        ),
        (
            WordRule::Prose,
            "我们|在|学习|中文|。|",
            "|我们|在|学习|中文|。",
        ),
        (WordRule::Prose, "שלום |עולם|", "|שלום |עולם"),
        (WordRule::Code, "名前|.|サイズ|", "|名前|.|サイズ"),
        (WordRule::Code, "can|'|t |stop|", "|can|'|t |stop"),
        (
            WordRule::Code,
            "foo|.|bar|(|x|) |-> |y|",
            "|foo|.|bar|(|x|) |-> |y",
        ),
        (WordRule::Code, "a|::|b|", "|a|::|b"),
        (WordRule::Code, "f|(|1|,|2|)|", "|f|(|1|,|2|)"),
        (
            WordRule::Code,
            "snake_case |+ |camelCase2|",
            "|snake_case |+ |camelCase2",
        ),
        (WordRule::Code, "x |= |1|.|5e3|", "|x |= |1|.|5e3"),
    ];
    for (rule, forward, backward) in table {
        let (text, expected) = marked(forward);
        let mut stops = Vec::new();
        let mut at = 0;
        while at < text.len() {
            at = next_word_boundary(text.as_str(), at, rule);
            stops.push(at);
        }
        assert_eq!(stops, expected, "{rule:?} {text:?} forward");
        let (_, mut expected) = marked(backward);
        expected.reverse();
        let mut stops = Vec::new();
        while at > 0 {
            at = previous_word_boundary(text.as_str(), at, rule);
            stops.push(at);
        }
        assert_eq!(stops, expected, "{rule:?} {text:?} backward");
    }
}

#[test]
fn word_at_double_click_covers_its_run() {
    for (rule, text, inside, affinity, word) in [
        (
            WordRule::Prose,
            "日本語のテキストを書く",
            "日本語のテ".len(),
            Affinity::After,
            "テキスト",
        ),
        (
            WordRule::Prose,
            "ไปที่บ้านของฉัน",
            "ไปที่บ้".len(),
            Affinity::After,
            "บ้าน",
        ),
        (WordRule::Prose, "a == b", 3, Affinity::After, "=="),
        (WordRule::Prose, "foo.bar", 5, Affinity::After, "foo.bar"),
        (WordRule::Code, "foo.bar", 5, Affinity::After, "bar"),
        (
            WordRule::Code,
            "snake_case word",
            2,
            Affinity::After,
            "snake_case",
        ),
        (WordRule::Prose, "foo bar", 3, Affinity::Before, "foo"),
        (WordRule::Prose, "foo bar", 3, Affinity::After, " "),
        (WordRule::Prose, "foo bar", 4, Affinity::Before, " "),
        (WordRule::Prose, "foo bar", 4, Affinity::After, "bar"),
        (WordRule::Prose, "foo bar", 0, Affinity::Before, "foo"),
        (WordRule::Prose, "foo bar", 7, Affinity::After, "bar"),
        (WordRule::Code, "foo.bar", 3, Affinity::Before, "foo"),
    ] {
        let range = word_range_at(text, inside, affinity, rule);
        assert_eq!(
            &text[range], word,
            "{rule:?} {text:?} {inside} {affinity:?}"
        );
    }
}
