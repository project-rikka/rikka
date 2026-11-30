use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use proton_vaults::{Entry, ItemType, Logo, SortKey};
use rikka_app::prelude::*;
use rikka_proton_pass::{ShareId, WifiSecurity};
use rikka_ui::hash_of;
use rikka_widgets::{column, row};

use crate::pass::{Pass, Popup, marks, rows};
use crate::{pane, wording};

const ROW: f32 = 60.0;
const SHELF: f32 = 36.0;
const DIVIDER: f32 = 9.0;
const SORT: &str = "proton-pass-sort";
const NEW: &str = "proton-pass-new";

const OFFERED: [Option<ItemType>; 9] = [
    Some(ItemType::Login),
    Some(ItemType::Alias),
    Some(ItemType::Note),
    Some(ItemType::Card),
    Some(ItemType::Identity),
    None,
    Some(ItemType::Wifi),
    Some(ItemType::SshKey),
    Some(ItemType::Custom),
];

struct Shelved {
    name: Label,
    mark: (MaterialSymbol, Color),
    count: usize,
    share: Option<ShareId>,
}

pub(crate) fn vaults(vault: &Pass) -> impl View {
    let mut shelves: Vec<Option<Shelved>> = vec![Some(Shelved {
        name: tr!("proton.pass.all-vaults"),
        mark: (MaterialSymbol::SHIELD, palette().accent),
        count: vault.vaults().all(),
        share: None,
    })];
    shelves.extend(vault.vaults().vaults().iter().map(|item_vault| {
        Some(Shelved {
            name: Label::from(item_vault.name.as_str()),
            mark: (
                marks::symbol_of(item_vault.icon),
                marks::shade_of(item_vault.color),
            ),
            count: vault.vaults().count(&item_vault.share),
            share: Some(item_vault.share.clone()),
        })
    }));
    shelves.push(None);
    shelves.push(Some(Shelved {
        name: tr!("proton.pass.trash"),
        mark: (MaterialSymbol::DELETE, palette().text_muted),
        count: vault.vaults().trashed(),
        share: None,
    }));
    let shelves = Arc::new(shelves);
    let reached = Arc::clone(&shelves);
    let named = Arc::clone(&shelves);
    let count = shelves.len();

    column! {
        container(
            row! {
                button(pane::labelled(MaterialSymbol::ADD, tr!("proton.pass.new-item")))
                    .primary()
                    .small()
                    .enabled(!vault.vaults().vaults().is_empty())
                    .on_press(|vault: &mut Pass| vault.popped(Some(Popup::New)))
                    .grow(1.0)
                    .build()
                    .keyed(NEW);
                button(icon(MaterialSymbol::ADD_MODERATOR).extent(Length::px(15.0)))
                    .ghost()
                    .small()
                    .icon_only()
                    .on_press(|vault: &mut Pass| vault.write_vault());
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width(),
        )
        .padding(Inset::xy(12.0, 12.0))
        .fill_width();
        lazy_column(count, move |slot| match &shelves[slot.index] {
            Some(shelved) => shelf(shelved, slot.selected).height(SHELF).build(),
            None => container(rule()).center().height(DIVIDER).fill_width().build(),
        })
        .estimate(SHELF)
        .gap(Space::HAIR)
        .padding(Inset::xy(8.0, 0.0))
        .selected(vault.shelf_at())
        .lit(true)
        .reachable(move |at| reached[at].is_some())
        .named(move |at| match &named[at] {
            Some(Shelved {
                share: Some(share), ..
            }) => hash_of(share),
            _ => hash_of(("shelf", at.min(1), at + 1 == count)),
        })
        .on_select(|vault: &mut Pass, at: usize| vault.shelve(at))
        .grow(1.0)
        .fill_width();
    }
    .width(pane::SIDEBAR)
    .fill_height()
}

pub(crate) fn creations() -> Element {
    menu()
        .items(OFFERED.iter().map(|offered| {
            match *offered {
                Some(item_type) => menu_item(named(item_type))
                    .icon(symbol(item_type))
                    .on_press(move |vault: &mut Pass| {
                        vault.popped(None);
                        vault.write(item_type);
                    }),
                None => menu_separator(),
            }
        }))
        .on_dismiss(|vault: &mut Pass| vault.popped(None))
        .build()
        .anchored(Anchor::below(NEW).offset(0.0, 4.0))
}

fn shelf(shelved: &Shelved, chosen: bool) -> Container {
    let (symbol, tint) = shelved.mark;
    let editing = shelved.share.clone();

    container(
        row! {
            marks::badge(symbol, tint, 26.0);
            text(shelved.name.clone())
                .label()
                .color(match chosen {
                    true => palette().accent,
                    false => palette().text,
                })
                .no_wrap()
                .grow(1.0);
            if let Some(share) = editing {
                button(icon(MaterialSymbol::EDIT).extent(Length::px(13.0)))
                    .ghost()
                    .small()
                    .icon_only()
                    .on_press(move |vault: &mut Pass| vault.edit_vault(&share));
            }
            text(wording::count(shelved.count)).caption().muted().no_wrap();
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width(),
    )
    .padding(Inset::xy(8.0, 0.0))
    .center()
    .fill_width()
}

pub(crate) fn toolbar(vault: &Pass) -> impl View {
    pane::toolbar(
        row! {
            text_field(vault.search())
                .placeholder(tr!("proton.pass.search"))
                .claims_focus(vault.seeking())
                .on_blur(Pass::sought)
                .control_size(ControlSize::Small)
                .on_change(|vault: &mut Pass| vault.look())
                .grow(1.0);
            button(
                row! {
                    icon(MaterialSymbol::SWAP_VERT).extent(Length::px(15.0));
                    text(sorting(vault.vaults().sorted())).caption().no_wrap();
                }
                .gap(Space::TIGHT)
                .align_items(Align::Center),
            )
            .ghost()
            .small()
            .on_press(|vault: &mut Pass| vault.popped(Some(Popup::Sort)))
            .build()
            .keyed(SORT);
            button(icon(MaterialSymbol::REFRESH).extent(Length::px(15.0)))
                .ghost()
                .small()
                .icon_only()
                .loading(vault.is_busy())
                .on_press(|vault: &mut Pass| vault.refresh());
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width(),
    )
}

pub(crate) fn sorts(chosen: SortKey) -> Element {
    menu()
        .items(SortKey::ALL.iter().map(|&key| {
            menu_item(sorting(key))
                .selected(key == chosen)
                .on_press(move |vault: &mut Pass| vault.sort(key))
        }))
        .on_dismiss(|vault: &mut Pass| vault.popped(None))
        .build()
        .anchored(Anchor::below(SORT).offset(0.0, 4.0))
}

pub(crate) fn view(vault: &Pass) -> Element {
    page_stack(vault.shelf_at(), items(vault))
        .named(vault.shelf_name())
        .build()
}

fn items(vault: &Pass) -> Element {
    let entries = Arc::clone(vault.vaults().shown());

    if entries.is_empty() {
        return match vault.is_busy() {
            true => motion::swap("reading", pane::working(tr!("proton.pass.reading"))),
            false => motion::swap(
                "empty",
                pane::nothing(MaterialSymbol::SHIELD_LOCK, tr!("proton.pass.empty")),
            ),
        };
    }

    let selected = vault.chosen().and_then(|(share, id)| {
        entries
            .iter()
            .position(|entry| &entry.share == share && &entry.id == id)
    });
    let named = Arc::clone(&entries);
    let logos = vault.logos().all();

    motion::swap(
        "items",
        lazy_column(entries.len(), move |slot| {
            cell(&entries[slot.index], &logos).height(ROW)
        })
        .uniform(ROW)
        .gap(Space::HAIR)
        .padding(Inset::xy(6.0, 4.0))
        .selected(selected)
        .lit(true)
        .named(move |at| hash_of((&named[at].share, &named[at].id)))
        .orders_by((vault.vaults().sorted(), vault.vaults().filter()))
        .place(vault.place())
        .on_select(|vault: &mut Pass, at: usize| vault.select(at))
        .on_visible(|vault: &mut Pass, visible: Range<usize>| vault.showing(visible))
        .grow(1.0)
        .fill_width(),
    )
}

fn cell(entry: &Entry, logos: &HashMap<String, Logo>) -> Element {
    let logo = entry.domain().and_then(|domain| logos.get(&domain));
    let mut cell = rows::cell(&entry.title, subtitle(entry), tint(entry.item_type)).logo(logo);

    if entry.pinned {
        cell = cell.mark(
            icon(MaterialSymbol::PUSH_PIN)
                .extent(Length::px(12.0))
                .color(palette().text_muted),
        );
    }
    if entry.has_code {
        cell = cell.mark(
            icon(MaterialSymbol::TIMER)
                .extent(Length::px(12.0))
                .color(palette().text_muted),
        );
    }

    cell.into()
}

pub(crate) fn subtitle(entry: &Entry) -> String {
    match entry.subtitle.is_empty() {
        true => named(entry.item_type).as_str().to_owned(),
        false => entry.subtitle.clone(),
    }
}

pub(crate) fn secured(security: i32) -> Label {
    match WifiSecurity::try_from(security) {
        Ok(WifiSecurity::Unspecified) | Err(_) => tr!("proton.pass.wifi-any"),
        Ok(security) => Label::from(security.as_str()),
    }
}

pub(crate) fn named(item_type: ItemType) -> Label {
    match item_type {
        ItemType::Login => tr!("proton.pass.kind.login"),
        ItemType::Alias => tr!("proton.pass.kind.alias"),
        ItemType::Note => tr!("proton.pass.kind.note"),
        ItemType::Card => tr!("proton.pass.kind.card"),
        ItemType::Identity => tr!("proton.pass.kind.identity"),
        ItemType::SshKey => tr!("proton.pass.kind.ssh"),
        ItemType::Wifi => tr!("proton.pass.kind.wifi"),
        ItemType::Custom => tr!("proton.pass.kind.custom"),
    }
}

pub(crate) fn symbol(item_type: ItemType) -> MaterialSymbol {
    match item_type {
        ItemType::Login => MaterialSymbol::KEY,
        ItemType::Alias => MaterialSymbol::ALTERNATE_EMAIL,
        ItemType::Note => MaterialSymbol::STICKY_NOTE_2,
        ItemType::Card => MaterialSymbol::CREDIT_CARD,
        ItemType::Identity => MaterialSymbol::BADGE,
        ItemType::SshKey => MaterialSymbol::TERMINAL,
        ItemType::Wifi => MaterialSymbol::WIFI,
        ItemType::Custom => MaterialSymbol::BOOKMARK_MANAGER,
    }
}

pub(crate) fn tint(item_type: ItemType) -> Color {
    match item_type {
        ItemType::Login => palette().accent,
        ItemType::Alias => palette().success,
        ItemType::Card => palette().warning,
        _ => palette().text_muted,
    }
}

fn sorting(sorted: SortKey) -> Label {
    match sorted {
        SortKey::Recent => tr!("proton.pass.sort.recent"),
        SortKey::TitleAscending => tr!("proton.pass.sort.title-ascending"),
        SortKey::TitleDescending => tr!("proton.pass.sort.title-descending"),
        SortKey::Oldest => tr!("proton.pass.sort.oldest"),
        SortKey::Newest => tr!("proton.pass.sort.newest"),
    }
}
