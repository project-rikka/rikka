use std::time::{Duration, Instant};

use discord_core::{Block, Inline};
use discord_markdown::parse;

const LONGEST_MESSAGE: usize = 4000;
const PATIENCE: Duration = Duration::from_secs(5);

fn block_depth(block: &Block) -> usize {
    1 + match block {
        Block::Paragraph(content) | Block::Heading { content, .. } | Block::Subtext(content) => {
            content.iter().map(inline_depth).max().unwrap_or(0)
        }
        Block::Quote(inner) => inner.iter().map(block_depth).max().unwrap_or(0),
        Block::List { items, .. } => items.iter().flatten().map(block_depth).max().unwrap_or(0),
        Block::Code { .. } => 0,
    }
}

fn inline_depth(inline: &Inline) -> usize {
    1 + match inline {
        Inline::Bold(inner)
        | Inline::Italic(inner)
        | Inline::Underline(inner)
        | Inline::Strike(inner)
        | Inline::Spoiler(inner)
        | Inline::Link { label: inner, .. } => inner.iter().map(inline_depth).max().unwrap_or(0),
        _ => 0,
    }
}

fn half(opening: &str, closing: &str) -> String {
    let half = LONGEST_MESSAGE / 2;
    opening.repeat(half / opening.len()) + &closing.repeat(half / closing.len())
}

#[test]
fn hostile_messages_parse_promptly() {
    let hostile = [
        half("[", "]("),
        half("[", "](\\)("),
        half("[", "]( \""),
        half("`", "a"),
        half("```", "a\n\n"),
        half("*_", "a"),
        half("**__~~||", "a"),
        half("||", "\\|"),
        half("<", ":"),
        half("http://a(", ")"),
        half("# ", "#"),
        half("a", " "),
    ];
    for message in hostile {
        let started = Instant::now();
        std::hint::black_box(parse(&message));
        let took = started.elapsed();
        assert!(took < PATIENCE, "{:?}… took {took:?}", &message[..12]);
    }
}

#[test]
fn nesting_is_bounded() {
    let nested = [
        "- ".repeat(LONGEST_MESSAGE / 2) + "x",
        "1. ".repeat(LONGEST_MESSAGE / 3) + "x",
        "*_".repeat(LONGEST_MESSAGE / 4) + "x" + &"_*".repeat(LONGEST_MESSAGE / 4),
        "||~~".repeat(LONGEST_MESSAGE / 8) + "x" + &"~~||".repeat(LONGEST_MESSAGE / 8),
    ];
    for message in nested {
        let rich = parse(&message);
        let deepest = rich.0.iter().map(block_depth).max().unwrap_or(0);
        assert!(deepest < 100, "{:?}… nests {deepest} deep", &message[..12]);
        assert!(rich.plain_text().contains('x'));
    }
}
