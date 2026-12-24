use std::time::{Duration, Instant};

use rikka_markdown::{MarkdownStream, markdown, markdown_text, streamed_markdown};
use rikka_renderer::Scene;
use rikka_test_property::Property;
use rikka_theme::Theme;
use rikka_types::Size;
use rikka_ui::*;
use rikka_widgets::*;

const VIEW: Size = Size::new(320.0, 420.0);
const PATIENCE: Duration = Duration::from_secs(2);
const FRAME: Duration = Duration::from_millis(40);

const PIECES: [&str; 26] = [
    "word ",
    "\n",
    "\n\n",
    "# ",
    "- ",
    "1. ",
    "> ",
    "```rust\nfn a() {}\n",
    "```\n",
    "`",
    "**",
    "_",
    "~~",
    "[a](b)",
    "![x](y.png)",
    "| a | b |\n|---|---|\n| 1 | 2 |\n",
    "[^1]",
    "[^1]: note\n",
    "<div>",
    "&amp;",
    "[r]: /to\n",
    "[r]",
    "    ",
    "---\n",
    "日本語",
    "👩‍👧",
];

#[derive(State)]
struct Page {
    whole: String,
    stream: MarkdownStream,
}

fn page(page: &Page) -> impl View {
    scrollable(
        column_of(vec![
            markdown(page.whole.as_str()).selectable("whole").build(),
            streamed_markdown(&page.stream).selectable("stream").build(),
        ])
        .fill_width(),
    )
    .grow(1.0)
}

#[test]
fn any_text_is_drawn_whole_and_as_it_arrives() {
    Property::new().cases(96).check(
        |source| {
            let text = source.text_of(&PIECES, 0..=16);
            let cuts = source.vec(0..=4, |source| source.below(text.len() + 1));
            (text, cuts)
        },
        |(text, mut cuts)| {
            let _ = markdown_text(&text);
            cuts.push(text.len());
            cuts.sort_unstable();
            let mut scene = Scene::new();
            let stream = MarkdownStream::default();
            let mut ui = TypedUi::new(
                Page {
                    whole: text.clone(),
                    stream: stream.clone(),
                },
                page,
                Theme::dark(),
            );
            ui.set_viewport(VIEW, 1.0);
            let mut now = Instant::now();
            for cut in cuts {
                stream.follow(Some(0), &text[..text.floor_char_boundary(cut)]);
                now += FRAME;
                ui.render(Rendering::new(&mut scene).with_time(now));
            }
        },
    );
}

#[test]
fn deeply_nested_text_is_drawn_promptly() {
    for depth in [40, 1000, 5000] {
        for text in [
            ">".repeat(depth) + " deep",
            "- ".repeat(depth) + "deep",
            "1. > ".repeat(depth) + "deep",
            "*a **b ".repeat(depth) + "deep",
            "[".repeat(depth) + "deep" + &"](x)".repeat(depth),
        ] {
            let started = Instant::now();
            let mut scene = Scene::new();
            let page = Page {
                whole: text.clone(),
                stream: MarkdownStream::default(),
            };
            let mut ui = TypedUi::new(page, self::page, Theme::dark());
            ui.set_viewport(VIEW, 1.0);
            ui.render(Rendering::new(&mut scene).with_time(started));
            let took = started.elapsed();
            assert!(took < PATIENCE, "{:?}… took {took:?}", &text[..8]);
        }
    }
}
