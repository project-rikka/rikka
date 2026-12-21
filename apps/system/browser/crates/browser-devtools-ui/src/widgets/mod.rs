pub(crate) mod object;
pub(crate) mod reps;
pub(crate) mod table;
pub(crate) mod tree;

use rikka_app::prelude::*;

pub(crate) const ROW: f32 = 22.0;
pub(crate) const BAR: f32 = 32.0;
pub(crate) const INDENT: f32 = 14.0;
pub(crate) const GLYPH: f32 = 16.0;
pub(crate) const CODE_SIZE: f32 = 12.0;

pub(crate) fn chord(text: &str) -> Option<rikka_input::Chord> {
    text.parse().ok()
}

pub(crate) fn glyph(symbol: MaterialSymbol) -> Button {
    button(icon(symbol).extent(Length::px(GLYPH)))
        .ghost()
        .icon_only()
        .small()
        .focusless()
}

pub(crate) fn toggle(symbol: MaterialSymbol, on: bool) -> Button {
    let face = icon(symbol).extent(Length::px(GLYPH));
    let face = match on {
        true => face.color(palette().accent),
        false => face,
    };
    let button = button(face).icon_only().small().focusless();
    match on {
        true => button.secondary(),
        false => button.ghost(),
    }
}

pub(crate) fn chip(label: Label, on: bool) -> Button {
    let button = button(text(label).caption().no_wrap()).small().focusless();
    match on {
        true => button.secondary(),
        false => button.ghost(),
    }
}

pub(crate) fn bar(children: impl IntoIterator<Item = Element>) -> Element {
    container(
        row_of(children)
            .gap(Space::TIGHT)
            .align_items(Align::Center)
            .padding(Inset::xy(Space::SNUG, Space::NONE))
            .fill(),
    )
    .height(BAR)
    .fill_width()
    .background(palette().surface)
    .any()
}

pub(crate) fn code(content: impl Into<String>) -> Text {
    text(content.into())
        .family(Family::Monospace)
        .text_size(CODE_SIZE)
        .no_wrap()
}

pub(crate) fn highlighted(source: &str, language: &str) -> RichText {
    let spans = rikka_syntax::Language::named(language)
        .map(|language| language.spans(source, theme().syntax()))
        .unwrap_or_default();
    rich_text(source)
        .spans(spans)
        .family(Family::Monospace)
        .text_size(CODE_SIZE)
}

pub(crate) fn heading(label: Label) -> Element {
    container(text(label).caption().semibold().muted().no_wrap())
        .padding(Inset::xy(Space::SNUG, Space::TIGHT))
        .fill_width()
        .any()
}

pub(crate) fn empty(symbol: MaterialSymbol, message: Label) -> Element {
    status_page(symbol, message).compact().any()
}

pub(crate) fn sidebar_tabs<S: State, T: Copy + PartialEq + 'static>(
    tabs: &[(T, Label)],
    selected: T,
    choose: impl Fn(&mut S, T) + 'static,
) -> Element {
    let at = tabs
        .iter()
        .position(|(tab, _)| *tab == selected)
        .unwrap_or(0);
    let labels: Vec<Label> = tabs.iter().map(|(_, label)| label.clone()).collect();
    let values: Vec<T> = tabs.iter().map(|(tab, _)| *tab).collect();
    let count = labels.len();
    container(
        lazy_row(count, move |slot| {
            container(text(labels[slot.index].clone()).label().no_wrap())
                .padding(Inset::xy(Space::SNUG, Space::TIGHT))
                .align_y(Align::Center)
                .height(Length::FILL)
                .any()
        })
        .selected(at)
        .lit(true)
        .on_select(move |state: &mut S, index: usize| {
            if let Some(tab) = values.get(index) {
                choose(state, *tab);
            }
        })
        .height(Length::FILL)
        .fill_width(),
    )
    .height(BAR)
    .fill_width()
    .background(palette().surface)
    .any()
}

pub(crate) fn layered(base: Element, overlays: Vec<Element>) -> Element {
    column_of(
        std::iter::once(base.fill()).chain(
            overlays
                .into_iter()
                .map(|overlay| overlay.position(0.0, 0.0)),
        ),
    )
    .fill()
    .any()
}

pub(crate) fn separator() -> Element {
    container(rule_upright()).height(GLYPH).any()
}

pub(crate) fn short_url(url: &str) -> String {
    let trimmed = url.split(['?', '#']).next().unwrap_or(url);
    match trimmed.trim_end_matches('/').rsplit('/').next() {
        Some(last)
            if !last.is_empty() && trimmed.contains("://") && trimmed.matches('/').count() > 2 =>
        {
            last.to_owned()
        }
        _ => trimmed.to_owned(),
    }
}

pub(crate) fn host_of(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|url| url.host_str().map(browser_pages::host_key))
        .unwrap_or_default()
}

pub(crate) fn duration(milliseconds: f64) -> String {
    match milliseconds {
        ms if ms < 1000.0 => format!("{} ms", ms.round() as i64),
        ms if ms < 60_000.0 => format!("{:.2} s", ms / 1000.0),
        ms => format!("{:.1} min", ms / 60_000.0),
    }
}
