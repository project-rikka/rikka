use rikka_app::prelude::*;

pub const LABEL_WIDTH: f32 = 96.0;
const GLYPH: f32 = 16.0;

pub fn heading(label: Label) -> Element {
    text(label).bold().no_wrap().any()
}

pub fn choice(label: Label, on: bool) -> Button {
    let base = button(text(label).caption().no_wrap()).small().focusless();
    match on {
        true => base.secondary(),
        false => base.ghost(),
    }
}

pub fn toggle<M>(label: Label, on: bool, set: impl IntoHandler<(bool,), (), M>) -> impl View {
    row_of([
        text(label).caption().no_wrap().grow(1.0).any(),
        switch(on)
            .control_size(ControlSize::Small)
            .on_toggle(set)
            .any(),
    ])
    .gap(Space::TIGHT)
    .align_items(Align::Center)
    .fill_width()
}

pub fn framed(parts: Vec<Element>) -> Element {
    surface(column_of(parts).gap(Space::TIGHT).fill_width())
}

pub fn folding(heading: Element, body: Option<Element>) -> Element {
    let body = body.map(|body| container(body).fill_width());
    surface(
        column_of([
            heading,
            collapsible(body).lead(Space::TIGHT).fill_width().any(),
        ])
        .gap(Space::NONE)
        .fill_width(),
    )
}

fn surface(content: impl View) -> Element {
    container(content)
        .background(palette().surface_variant)
        .radius(Corner::Item)
        .padding(Space::SNUG)
        .fill_width()
        .any()
}

pub fn labelled(label: Label, control: impl View, trailing: Option<Element>) -> Element {
    let mut parts = vec![
        text(label).caption().no_wrap().width(LABEL_WIDTH).any(),
        container(control).grow(1.0).any(),
    ];
    parts.extend(trailing);
    row_of(parts)
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .fill_width()
        .any()
}

pub fn glyph(symbol: MaterialSymbol) -> Button {
    button(icon(symbol).extent(Length::px(GLYPH)))
        .icon_only()
        .small()
        .focusless()
}

pub fn glyph_menu(
    symbol: MaterialSymbol,
    items: impl Fn() -> Vec<MenuItem> + 'static,
) -> MenuButton {
    menu_button(icon(symbol).extent(Length::px(GLYPH)), items)
        .icon_only()
        .small()
        .focusless()
}

pub fn fold(open: bool) -> Button {
    button(twistie(open, GLYPH, palette().text))
        .icon_only()
        .small()
        .focusless()
}

pub fn foldout<M>(
    title: Label,
    open: bool,
    toggle: impl IntoHandler<(), (), M>,
    trailing: Option<Element>,
    body: Option<Element>,
) -> Element {
    let title = button(
        row_of([twistie(open, GLYPH, palette().text).any(), heading(title)])
            .gap(Space::TIGHT)
            .align_items(Align::Center),
    )
    .ghost()
    .small()
    .focusless()
    .on_press(toggle);
    let header = [title.any(), spacer().grow(1.0).any()]
        .into_iter()
        .chain(trailing);
    column_of([
        row_of(header).align_items(Align::Center).fill_width().any(),
        collapsible(body).lead(Space::TIGHT).fill_width().any(),
    ])
    .fill_width()
    .any()
}

pub fn key_controls<K, C>(
    here: bool,
    keyed: bool,
    key: impl IntoHandler<(), (), K>,
    clear: impl IntoHandler<(), (), C>,
) -> Element {
    let key = glyph(MaterialSymbol::DIAMOND).on_press(key);
    let key = match (here, keyed) {
        (true, _) => key.primary(),
        (false, true) => key.secondary(),
        (false, false) => key.ghost(),
    };
    let reset = glyph(MaterialSymbol::RESTART_ALT)
        .ghost()
        .enabled(keyed)
        .on_press(clear)
        .tooltip(tr!("animator.tip.clear_keys"));
    row_of([key.tooltip(tr!("animator.tip.add_key")), reset])
        .gap(Space::NONE)
        .any()
}
