use std::collections::BTreeSet;

use animator_effects::{
    Card, Family, Form, MIX, PRESENCE, REACH, REACHES, Section, Stack, control_key, family_key,
    option_key,
};
use animator_look::world::LightKind;
use animator_look::{GraphRef, SocketKey, Target};
use animator_ui::{fold, folding, glyph_menu, heading};
use rikka_app::prelude::*;
use rikka_shader_graph::{Graph, NodeId, Report, Scope, SocketRef};
use rikka_widgets::node_canvas::Item;

use crate::canvas_data::node_key;
use crate::sockets::{Field, SocketRow, applicable, socket_rows_checked};
use crate::traits::Desk;
use crate::views::picker::{ADD, picker};
use crate::views::properties::{current_value, graph_section, socket};
use crate::views::wording;

const PADDING: f32 = 12.0;
const CUSTOM_PRIMARY: usize = 3;
const CHIPS_PER_LINE: usize = 4;

pub(crate) fn family_icon(family: Option<Family>) -> MaterialSymbol {
    match family {
        Some(Family::Light) => MaterialSymbol::AUTO_AWESOME,
        Some(Family::Color) => MaterialSymbol::PALETTE,
        Some(Family::Blur) => MaterialSymbol::BLUR_ON,
        Some(Family::Lens) => MaterialSymbol::CENTER_FOCUS_WEAK,
        Some(Family::Film) => MaterialSymbol::MOVIE,
        Some(Family::Stylize) => MaterialSymbol::BRUSH,
        Some(Family::Detail) => MaterialSymbol::DEBLUR,
        Some(Family::Motion) => MaterialSymbol::SPEED,
        Some(Family::Sky) => MaterialSymbol::PARTLY_CLOUDY_DAY,
        Some(Family::Lighting) => MaterialSymbol::LIGHTBULB,
        Some(Family::Weather) => MaterialSymbol::GRAIN,
        Some(Family::Render) => MaterialSymbol::TUNE,
        Some(Family::Stage) => MaterialSymbol::LAYERS,
        Some(Family::Shading) => MaterialSymbol::CONTRAST,
        Some(Family::Edge) => MaterialSymbol::BORDER_OUTER,
        Some(Family::Surface) => MaterialSymbol::GRADIENT,
        Some(Family::Print) => MaterialSymbol::DRAW,
        None => MaterialSymbol::EXTENSION,
    }
}

pub(crate) fn stack(desk: Desk<'_>) -> Element {
    let Some((at, graph)) = desk.shown() else {
        return start_page(desk);
    };
    let stack = Stack::read(graph, desk.library());
    let report = graph.validate(desk.library());
    let mut parts = Vec::new();
    if let Some(false) = desk.figure_uses_shown() {
        parts.push(figure_bar(desk));
    }
    parts.extend(sections(desk, &at, graph, &report, &stack));
    if at == GraphRef::World {
        parts.push(light_buttons(desk));
    }
    parts.push(add_button(desk, &at));
    parts.push(details(desk, &at, graph));
    let mut layers = vec![motion::swap(
        ("animator-shader-stack", format!("{at:?}")),
        scrollable(
            column_of(parts)
                .gap(Space::SNUG)
                .padding(Inset::all(PADDING))
                .fill_width(),
        )
        .fill(),
    )];
    layers.extend(picker(desk, &at));
    column_of(layers).fill().any()
}

fn details(desk: Desk<'_>, at: &GraphRef, graph: &Graph) -> Element {
    let open = desk.shader().details;
    let toggle = desk.act(move |studio| {
        motion::reshape();
        studio.show_details(!open);
    });
    let title = row_of([
        fold(open).ghost().on_press(toggle).any(),
        heading(tr!("animator.shader.details")),
    ])
    .gap(Space::TIGHT)
    .align_items(Align::Center)
    .fill_width()
    .any();
    folding(title, open.then(|| graph_section(desk, at, graph)))
}

fn start_page(desk: Desk<'_>) -> Element {
    status_page(MaterialSymbol::CONTRAST, tr!("animator.shader.no_stack"))
        .action(
            button(text(tr!("animator.shader.start_stack")))
                .small()
                .focusless()
                .on_press(desk.act(|studio| studio.start_stack())),
        )
        .fill()
        .any()
}

fn figure_bar(desk: Desk<'_>) -> Element {
    let Some(figure) = desk.slot_figure() else {
        return spacer().height(0.0).any();
    };
    let shared = desk.material_users();
    row_of([
        text(tr!("animator.shader.stack_users", count = shared))
            .caption()
            .muted()
            .grow(1.0)
            .any(),
        button(text(tr!(
            "animator.shader.use_for_figure",
            figure = figure.name.as_str()
        )))
        .small()
        .secondary()
        .focusless()
        .on_press(desk.act(|studio| studio.use_for_figure()))
        .any(),
    ])
    .gap(Space::TIGHT)
    .align_items(Align::Center)
    .fill_width()
    .build()
    .keyed("animator-shader-figure-bar")
    .transition(motion::fade())
}

fn heading_of(section: Section, card: &Card) -> Option<Label> {
    match section {
        Section::Scene => Some(tr!("animator.shader.section.scene")),
        Section::Display => Some(tr!("animator.shader.section.display")),
        Section::Layer => Some(tr!("animator.shader.section.layers")),
        Section::Port(_) => Some(tr!(&family_key(
            card.recipe.map_or(Family::Render, |recipe| recipe.family)
        ))),
        Section::Tone | Section::Base => None,
    }
}

fn sections(
    desk: Desk<'_>,
    at: &GraphRef,
    graph: &Graph,
    report: &Report,
    stack: &Stack,
) -> Vec<Element> {
    let cards: Vec<&Card> = match stack.kind {
        rikka_shader_graph::GraphKind::World => {
            let mut sorted: Vec<&Card> = stack.cards.iter().collect();
            sorted.sort_by_key(|card| card.recipe.map_or(Family::Render, |recipe| recipe.family));
            sorted
        }
        _ => stack.cards.iter().collect(),
    };
    let mut parts = Vec::new();
    let mut shown: Option<Label> = None;
    for (index, card) in cards.iter().enumerate() {
        if let Some(title) = heading_of(card.section, card)
            && shown.as_ref() != Some(&title)
        {
            parts.push(
                text(title.clone())
                    .caption()
                    .muted()
                    .bold()
                    .no_wrap()
                    .build()
                    .keyed(("animator-shader-section", title.to_string()))
                    .transition(motion::fade()),
            );
            shown = Some(title);
        }
        let neighbours = Neighbours::of(&cards, index);
        parts.push(card_view(desk, at, graph, report, card, neighbours));
    }
    parts
}

struct Neighbours {
    before: Option<NodeId>,
    after: Option<Option<NodeId>>,
}

impl Neighbours {
    fn of(cards: &[&Card], index: usize) -> Self {
        let card = cards[index];
        let same: Vec<NodeId> = cards
            .iter()
            .filter(|other| other.section == card.section)
            .map(|other| other.node)
            .collect();
        let at = same.iter().position(|node| *node == card.node).unwrap_or(0);
        Self {
            before: at.checked_sub(1).map(|earlier| same[earlier]),
            after: (at + 1 < same.len()).then(|| same.get(at + 2).copied()),
        }
    }
}

fn title_of(desk: Desk<'_>, graph: &Graph, card: &Card) -> Label {
    match card.recipe {
        Some(recipe) => tr!(&recipe.title_key()),
        None => Label::from(
            graph
                .body()
                .node(card.node)
                .map(|node| node.kind.title(desk.library()))
                .unwrap_or_default(),
        ),
    }
}

fn card_view(
    desk: Desk<'_>,
    at: &GraphRef,
    graph: &Graph,
    report: &Report,
    card: &Card,
    neighbours: Neighbours,
) -> Element {
    let node = card.node;
    let shader = desk.shader();
    let chosen = shader.path.is_empty() && shader.selection().contains(Item::Node(node_key(node)));
    let unfolded = shader.unfolded.contains(&(at.clone(), node));
    let palette = palette();
    let mut body = Vec::new();
    if card.on {
        body.extend(controls(desk, at, graph, report, card, unfolded));
    }
    let content = column_of([
        header(desk, graph, card, neighbours),
        collapsible((!body.is_empty()).then(|| column_of(body).gap(Space::TIGHT).fill_width()))
            .lead(Space::TIGHT)
            .fill_width()
            .any(),
    ])
    .gap(Space::NONE)
    .fill_width();
    container(content)
        .background(palette.surface_variant)
        .border(
            1.0,
            match chosen {
                true => palette.accent,
                false => palette.surface_variant,
            },
        )
        .radius(Corner::Item)
        .padding(Space::SNUG)
        .fill_width()
        .build()
        .keyed(("animator-shader-card", format!("{at:?}"), node.get()))
        .transition(motion::pop())
}

fn header(desk: Desk<'_>, graph: &Graph, card: &Card, neighbours: Neighbours) -> Element {
    let node = card.node;
    let family = card.recipe.map(|recipe| recipe.family);
    let title = text(title_of(desk, graph, card)).bold().no_wrap();
    let title = match card.on {
        true => title.any(),
        false => title.muted().any(),
    };
    let title = match card.recipe {
        Some(recipe) => container(title).tooltip(tr!(&recipe.summary_key())).any(),
        None => title,
    };
    let mut parts = vec![
        icon(family_icon(family)).extent(Length::px(18.0)).any(),
        container(title).grow(1.0).any(),
    ];
    if card.section != Section::Base {
        parts.push(
            switch(card.on)
                .control_size(ControlSize::Small)
                .on_toggle(desk.act_with(move |studio, on: bool| studio.switch_card(node, on)))
                .any(),
        );
    }
    let items = card_menu(desk, card, neighbours);
    parts.push(
        glyph_menu(MaterialSymbol::MORE_VERT, move || items.clone())
            .tooltip(tr!("animator.shader.card.menu"))
            .any(),
    );
    container(
        row_of(parts)
            .gap(Space::TIGHT)
            .align_items(Align::Center)
            .fill_width(),
    )
    .on_press(desk.act(move |studio| studio.point_at(node)))
    .focusless()
    .fill_width()
    .any()
}

fn card_menu(desk: Desk<'_>, card: &Card, neighbours: Neighbours) -> Vec<MenuItem> {
    let node = card.node;
    let movable = card.is_movable();
    let mut items = Vec::new();
    if movable {
        let before = neighbours.before;
        items.push(
            menu_item(tr!("animator.shader.card.move_up"))
                .icon(MaterialSymbol::ARROW_UPWARD)
                .enabled(before.is_some())
                .on_press(desk.act(move |studio| studio.move_card(node, before))),
        );
        let after = neighbours.after;
        items.push(
            menu_item(tr!("animator.shader.card.move_down"))
                .icon(MaterialSymbol::ARROW_DOWNWARD)
                .enabled(after.is_some())
                .on_press(desk.act(move |studio| {
                    if let Some(before) = after {
                        studio.move_card(node, before);
                    }
                })),
        );
        items.push(menu_separator());
    }
    if card.section != Section::Base {
        items.push(
            menu_item(tr!("animator.shader.card.duplicate"))
                .icon(MaterialSymbol::CONTENT_COPY)
                .on_press(desk.act(move |studio| studio.duplicate_card(node))),
        );
    }
    items.push(
        menu_item(tr!("animator.shader.card.reset"))
            .icon(MaterialSymbol::RESTART_ALT)
            .enabled(card.form != Form::Custom)
            .on_press(desk.act(move |studio| studio.reset_card(node))),
    );
    items.push(
        menu_item(tr!("animator.shader.card.show_nodes"))
            .icon(MaterialSymbol::ACCOUNT_TREE)
            .on_press(desk.act(move |studio| studio.show_in_nodes(node))),
    );
    if card.section != Section::Base {
        items.push(menu_separator());
        items.push(
            menu_item(tr!("animator.shader.card.remove"))
                .icon(MaterialSymbol::DELETE)
                .on_press(desk.act(move |studio| studio.remove_card(node))),
        );
    }
    items
}

fn translated(row: SocketRow, known: bool) -> SocketRow {
    match (&row.field, known) {
        (Field::Options(options), true) => SocketRow {
            field: Field::Options(
                options
                    .iter()
                    .map(|option| tr!(&option_key(option)).to_string())
                    .collect(),
            ),
            ..row
        },
        _ => row,
    }
}

fn controls(
    desk: Desk<'_>,
    at: &GraphRef,
    graph: &Graph,
    report: &Report,
    card: &Card,
    unfolded: bool,
) -> Vec<Element> {
    let node = card.node;
    let known = card.recipe.is_some();
    let rows = socket_rows_checked(graph, desk.library(), report, &Scope::Main, node);
    let rows = match graph.body().node(node) {
        Some(held) => applicable(&held.kind, rows, |row| {
            current_value(desk, at, &Scope::Main, node, row)
        }),
        None => rows,
    };
    let rows: Vec<SocketRow> = rows
        .into_iter()
        .filter(|row| row.field != Field::Link && row.port != PRESENCE)
        .map(|row| translated(row, known))
        .collect();
    let primary: Vec<&str> = match card.recipe {
        Some(recipe) => std::iter::once(MIX)
            .chain(recipe.primary.iter().copied())
            .collect(),
        None => rows
            .iter()
            .take(CUSTOM_PRIMARY)
            .map(|row| row.port.as_str())
            .collect(),
    };
    let primary: Vec<String> = primary.into_iter().map(str::to_owned).collect();
    let label = |row: &SocketRow| match known {
        true => tr!(&control_key(&row.port)),
        false => Label::from(row.port.clone()),
    };
    let mut parts = Vec::new();
    if let Some(row) = rows.iter().find(|row| row.port == REACH) {
        parts.push(reach(desk, at, node, row));
    }
    if let Some(chips) = parts_chips(desk, card) {
        parts.push(chips);
    }
    for name in &primary {
        if let Some(row) = rows.iter().find(|row| row.port == *name) {
            let title = label(row);
            parts.push(socket(desk, at, &Scope::Main, node, row.clone(), title));
        }
    }
    let rest: Vec<Element> = rows
        .iter()
        .filter(|row| row.port != REACH && !primary.contains(&row.port))
        .map(|row| {
            let title = label(row);
            socket(desk, at, &Scope::Main, node, row.clone(), title)
        })
        .collect();
    if !rest.is_empty() {
        parts.push(
            row_of([
                fold(unfolded)
                    .on_press(desk.act(move |studio| studio.toggle_unfolded(node)))
                    .any(),
                text(tr!("animator.shader.card.more"))
                    .caption()
                    .muted()
                    .any(),
            ])
            .gap(Space::TIGHT)
            .align_items(Align::Center)
            .any(),
        );
        parts.push(
            collapsible(unfolded.then(|| column_of(rest).gap(Space::TIGHT).fill_width()))
                .fill_width()
                .any(),
        );
    }
    parts
}

fn reach(desk: Desk<'_>, at: &GraphRef, node: NodeId, row: &SocketRow) -> Element {
    let key = Target::Socket(SocketKey::new(
        at.clone(),
        SocketRef::new(Scope::Main, node, REACH),
    ));
    let held = desk
        .value(&key)
        .or_else(|| match &row.state {
            crate::sockets::SocketState::Set(value) => Some(value.clone()),
            _ => None,
        })
        .and_then(|value| value.number())
        .map_or(0, |value| value.values()[0].round().max(0.0) as usize);
    segmented(held.min(REACHES.len() - 1))
        .segments(REACHES.iter().map(|reach| tr!(&option_key(reach))))
        .control_size(ControlSize::Small)
        .focusless()
        .on_select(desk.act_with(move |studio, index: usize| {
            studio.set_value(key.clone(), Some((index as f32).into()), None);
        }))
        .fill_width()
        .any()
}

fn parts_chips(desk: Desk<'_>, card: &Card) -> Option<Element> {
    if card.section != Section::Layer || card.form != Form::Wrapped {
        return None;
    }
    let (_, parts) = desk.card_parts(card)?;
    if parts.len() < 2 {
        return None;
    }
    let node = card.node;
    let chosen: BTreeSet<&'static str> = parts
        .iter()
        .filter(|(_, on)| *on)
        .map(|(class, _)| *class)
        .collect();
    let chips: Vec<Element> = parts
        .iter()
        .map(|(class, on)| {
            let class = *class;
            let mut next = chosen.clone();
            match *on {
                true => next.remove(class),
                false => next.insert(class),
            };
            animator_ui::choice(wording::class(class), *on)
                .enabled(!(*on && chosen.len() == 1))
                .on_press(desk.act(move |studio| studio.set_parts(node, next.clone())))
                .any()
        })
        .collect();
    let mut lines = vec![heading(tr!("animator.shader.card.parts"))];
    let mut chips = chips.into_iter().peekable();
    while chips.peek().is_some() {
        let line: Vec<Element> = chips.by_ref().take(CHIPS_PER_LINE).collect();
        lines.push(row_of(line).gap(Space::TIGHT).any());
    }
    Some(column_of(lines).gap(Space::TIGHT).fill_width().any())
}

fn light_buttons(desk: Desk<'_>) -> Element {
    let adding = |kind: LightKind, glyph: MaterialSymbol, label: Label| {
        container(
            button(
                row_of([
                    icon(glyph).extent(Length::px(18.0)).any(),
                    text(label).no_wrap().any(),
                ])
                .gap(Space::TIGHT)
                .align_items(Align::Center),
            )
            .secondary()
            .focusless()
            .on_press(desk.act(move |studio| studio.add_light(kind)))
            .fill_width(),
        )
        .grow(1.0)
        .any()
    };
    row_of([
        adding(
            LightKind::Point,
            MaterialSymbol::LIGHTBULB,
            tr!("animator.shader.add_point_light"),
        ),
        adding(
            LightKind::Spot,
            MaterialSymbol::HIGHLIGHT,
            tr!("animator.shader.add_spot_light"),
        ),
    ])
    .gap(Space::TIGHT)
    .fill_width()
    .any()
}

fn add_button(desk: Desk<'_>, at: &GraphRef) -> Element {
    let label = match at {
        GraphRef::Material(_) => tr!("animator.shader.add_layer"),
        GraphRef::World | GraphRef::Composite => tr!("animator.shader.add_effect"),
    };
    button(
        row_of([
            icon(MaterialSymbol::ADD).extent(Length::px(18.0)).any(),
            text(label).any(),
        ])
        .gap(Space::TIGHT)
        .align_items(Align::Center),
    )
    .secondary()
    .focusless()
    .on_press(desk.act(|studio| studio.open_adding()))
    .fill_width()
    .build()
    .keyed(ADD)
}
