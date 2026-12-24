use rikka_app::prelude::*;
use rikka_ui::hash_of;
use rikka_widgets::{column, row};
use social_workspace::{Axis as Along, Half, Held, PaneId, Shown, Tree};

use crate::social::{GUTTER, Social};
use crate::{alerts, finder_view, header, inbox, rail, saved, settings, start, strip};

const SEARCH_WIDTH: f32 = 420.0;

pub(crate) fn caption_bar(_: &Social) -> Option<CaptionBar> {
    Some(
        caption()
            .leading(
                row! {
                    icon(MaterialSymbol::FORUM).extent(Length::px(18.0)).color(palette().accent);
                    text(tr!("social.title")).label().semibold().no_wrap();
                }
                .gap(Space::SNUG)
                .align_items(Align::Center),
            )
            .center(
                button(
                    row! {
                        icon(MaterialSymbol::SEARCH).extent(Length::px(16.0)).color(palette().text_muted);
                        text(tr!("social.finder.placeholder")).label().muted().no_wrap().grow(1.0);
                        text("Ctrl+K").caption().muted().no_wrap();
                    }
                    .gap(Space::SNUG)
                    .align_items(Align::Center),
                )
                .secondary()
                .small()
                .on_press(Social::toggle_finder)
                .width(SEARCH_WIDTH),
            )
            .into(),
    )
}

pub(crate) fn view(social: &Social) -> Element {
    if let Some(held) = social.takes_over() {
        return whole(social, held);
    }
    let body = row! {
        component(|social: &Social| social, rail::view).fill_height();
        column! {
            component(|social: &Social| social, workspace).grow(1.0).fill_width();
            component(|social: &Social| social, strip::view).fill_width();
        }
        .grow(1.0)
        .fill_height();
    }
    .fill();
    let mut layers = vec![body.any()];
    layers.extend(finder_view::view(social));
    column_of(layers)
        .fill()
        .background(palette().background)
        .any()
}

pub(crate) fn whole(social: &Social, held: Held) -> Element {
    match social.surface(held.service) {
        Some(surface) => container(surface.view(held.view)).fill().any(),
        None => Element::empty(),
    }
}

fn workspace(social: &Social) -> Element {
    container(tree_view(social.workspace.tree(), Vec::new()))
        .fill()
        .any()
}

fn tree_view(tree: &Tree<PaneId>, path: Vec<Half>) -> Element {
    match tree {
        Tree::Leaf(pane) => component_with(|social: &Social| social, *pane, pane_view)
            .fill()
            .build()
            .keyed(("social-pane", *pane))
            .transition(fade_scale()),
        Tree::Split {
            axis,
            ratio,
            first,
            second,
        } => {
            let first_path = [path.clone(), vec![Half::First]].concat();
            let second_path = [path.clone(), vec![Half::Second]].concat();
            let along = match axis {
                Along::Row => Axis::Horizontal,
                Along::Column => Axis::Vertical,
            };
            split(
                along,
                *ratio,
                tree_view(first, first_path),
                tree_view(second, second_path),
            )
            .on_resize(move |social: &mut Social, ratio: f32| social.set_ratio(&path, ratio))
            .fill()
            .any()
        }
    }
}

fn shown_key(shown: &Shown) -> u64 {
    match shown {
        Shown::Inbox(_) => hash_of("inbox"),
        other => hash_of(other),
    }
}

pub(crate) fn pane_content(social: &Social, pane: PaneId) -> Element {
    let Some(entry) = social.panes.get(&pane) else {
        return Element::empty();
    };
    let shown = entry.shown();
    let depth = usize::from(shown != &Shown::Start);
    let scrolls = &entry.scrolls;
    let content = match shown {
        Shown::Start => start::view(social, pane),
        Shown::Service { service, view } => match social.surface(service) {
            Some(surface) => surface.view(*view),
            None => Element::empty(),
        },
        Shown::Inbox(pick) => inbox::view(social, pane, pick.as_ref(), &scrolls.inbox),
        Shown::Alerts => alerts::view(social, pane, &scrolls.alerts),
        Shown::Saved => saved::view(social, pane, &scrolls.saved),
        Shown::Settings => settings::view(social),
    };
    page_stack(depth, content.fill())
        .named(shown_key(shown))
        .any()
}

fn pane_view(social: &Social, pane: &PaneId) -> Element {
    let pane = *pane;
    let split = social.is_split();
    let focused = split && social.focus() == pane;
    let body = press_within(column! {
        if split {
            motion::unfold(("social-pane-header", pane), header::view(social, pane, focused));
        }
        pane_content(social, pane).grow(1.0).fill_width();
    })
    .on_press(move |social: &mut Social| social.pressed(pane))
    .fill();
    container(body)
        .fill()
        .background(palette().surface)
        .border(
            1.0,
            match focused {
                true => palette().accent,
                false => palette().outline,
            },
        )
        .radius(Corner::Panel)
        .clip_content()
        .margin(GUTTER / 2.0)
        .any()
}
