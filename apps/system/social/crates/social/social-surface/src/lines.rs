use rikka_ui::text::Text;
use rikka_ui::{Element, Length, Styled, View};
use rikka_widgets::container;

/// Shows `content` at most `lines` rows of `line` pixels tall and clips the rest.
#[must_use]
pub fn clamp(content: Text, lines: f32, line: f32) -> Element {
    container(content)
        .max_height(Length::px(lines * line))
        .clip_content()
        .any()
}
