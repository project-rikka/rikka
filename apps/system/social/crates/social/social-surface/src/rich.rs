use rikka_types::Color;
use rikka_ui::{Element, Styled, TextSpan, TextStyled, View, font};
use rikka_widgets::rich_text;
use social_kit::{Mark, Rich};

pub fn rich<S: 'static>(
    content: &Rich,
    size: f32,
    leading: f32,
    link: Color,
    subject: u64,
    follow: fn(&mut S, String),
) -> Element {
    let mut spans = Vec::new();
    let mut links = Vec::new();
    let mut targets = Vec::new();
    for marked in content.marks() {
        let span = TextSpan::new(marked.range.clone());
        match &marked.mark {
            Mark::Bold => spans.push(span.weight(font::BOLD)),
            Mark::Link(url) => {
                spans.push(span.color(link));
                links.push(marked.range.clone());
                targets.push(url.clone());
            }
        }
    }
    let mut run = rich_text(content.text().to_owned())
        .spans(spans)
        .text_size(size)
        .line_height((size * leading).round())
        .selectable(("social-rich-text", subject));
    if !links.is_empty() {
        run = run
            .links(links)
            .on_link(move |state: &mut S, index: usize| {
                if let Some(url) = targets.get(index) {
                    follow(state, url.clone());
                }
            });
    }
    run.fill_width().any()
}
