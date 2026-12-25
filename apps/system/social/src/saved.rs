use std::rc::Rc;

use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use social_kit::Saved;
use social_workspace::PaneId;

use crate::social::Social;

const ROW: f32 = 72.0;
const THUMB_WIDTH: f32 = 96.0;
const THUMB_HEIGHT: f32 = 54.0;
const WIDTH: f32 = 720.0;

struct Line {
    saved: Saved,
    mark: IconSource,
    accent: Color,
}

pub(crate) fn view(social: &Social, pane: PaneId, place: &Place) -> Element {
    let lines: Rc<Vec<Line>> = Rc::new(
        social
            .saved_items()
            .iter()
            .filter_map(|saved| {
                let service = social.surface(&saved.service)?.service();
                Some(Line {
                    saved: saved.clone(),
                    mark: social_surface::mark(service),
                    accent: social_surface::accent(service),
                })
            })
            .collect(),
    );
    if lines.is_empty() {
        return status_page(MaterialSymbol::BOOKMARKS, tr!("social.saved.empty"))
            .fill()
            .any();
    }
    let shown = Rc::clone(&lines);
    let named = Rc::clone(&lines);
    let opened = Rc::clone(&lines);
    container(
        lazy_column(lines.len(), move |slot| line(&shown[slot.index]))
            .uniform(Length::px(ROW))
            .place(place)
            .named(move |index| {
                named
                    .get(index)
                    .map_or(0, |line| rikka_ui::hash_of(&line.saved.address.url))
            })
            .on_select(move |social: &mut Social, index: usize| {
                if let Some(line) = opened.get(index) {
                    social.open_saved(pane, &line.saved);
                }
            })
            .max_width(Length::px(WIDTH))
            .fill(),
    )
    .align_x(Align::Center)
    .fill()
    .any()
}

fn line(line: &Line) -> Element {
    let saved = &line.saved;
    let url = saved.address.url.clone();
    let thumb = match saved
        .picture
        .as_deref()
        .and_then(social_surface::pictures::fetched)
    {
        Some(bytes) => image(bytes).fit(ImageFit::Cover).fill().any(),
        None => container(
            icon(line.mark.clone())
                .extent(Length::px(24.0))
                .color(line.accent),
        )
        .center()
        .fill()
        .any(),
    };
    row! {
        container(thumb)
            .size(Length::px(THUMB_WIDTH), Length::px(THUMB_HEIGHT))
            .background(palette().surface_variant)
            .radius(Corner::Control)
            .clip_content();
        column! {
            text(saved.title.clone()).label().medium().no_wrap().fill_width();
            row! {
                icon(line.mark.clone()).extent(Length::px(14.0)).color(line.accent);
                text(saved.detail.clone()).caption().muted().no_wrap().grow(1.0).min_width(0.0);
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center)
            .fill_width();
        }
        .gap(Space::HAIR)
        .grow(1.0)
        .min_width(0.0);
        button(icon(MaterialSymbol::BOOKMARK_REMOVE).extent(Length::px(18.0)))
            .ghost()
            .icon_only()
            .small()
            .focusless()
            .on_press(move |social: &mut Social| social.unkeep(url.clone()))
            .tooltip(tr!("social.saved.remove"));
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .padding(Inset::xy(Space::NORMAL, Space::NONE))
    .height(ROW)
    .fill_width()
    .any()
}
