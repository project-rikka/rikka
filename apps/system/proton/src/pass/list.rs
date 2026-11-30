use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use proton_vaults::{Entry, ItemScope, ItemType, Logo, SortKey};
use rikka_app::prelude::*;
use rikka_proton_pass::{ShareId, WifiSecurity};
use rikka_ui::{DRAG_SLOP, DragActions, DragStart, Event, EventCtx, hash_of};
use rikka_widgets::{Surface, drag_chip, row};

use crate::pane;
use crate::pass::{Lift, Pass, Popup, carry, rows, shelves};

const ROW: f32 = 60.0;
const SORT: &str = "proton-pass-sort";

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
        .anchored(shelves::new_anchor())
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

pub(crate) fn view(vault: &Pass, shelf: usize) -> Element {
    page_stack(shelf, items(vault))
        .named(vault.shelf_name())
        .build()
}

fn items(vault: &Pass) -> Element {
    let entries = Arc::clone(vault.vaults().shown());

    if entries.is_empty() {
        let filed = vault.vaults().selected().is_some_and(|at| !at.is_vault())
            && vault.vaults().scope() == ItemScope::All
            && vault.vaults().filter().is_empty();
        return match vault.is_busy() {
            true => motion::swap("reading", pane::working(tr!("proton.pass.reading"))),
            false => motion::swap(
                ("empty", filed),
                pane::nothing(
                    match filed {
                        true => MaterialSymbol::FOLDER_OPEN,
                        false => MaterialSymbol::SHIELD_LOCK,
                    },
                    match filed {
                        true => tr!("proton.pass.folder-empty"),
                        false => tr!("proton.pass.empty"),
                    },
                ),
            ),
        };
    }

    let selected = vault.chosen().and_then(|(share, id)| {
        entries
            .iter()
            .position(|entry| &entry.share == share && &entry.id == id)
    });
    let named = Arc::clone(&entries);
    let lifted = Arc::clone(&entries);
    let logos = vault.logos().all();
    let lifting = Rc::clone(vault.lifting());
    let movable: HashSet<ShareId> = match vault.vaults().scope() {
        ItemScope::All => vault
            .vaults()
            .vaults()
            .iter()
            .filter(|item_vault| item_vault.writable)
            .map(|item_vault| item_vault.share.clone())
            .collect(),
        ItemScope::Trash => HashSet::new(),
    };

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
        .on_pointer(move |event, ctx, surface| {
            lift(event, ctx, surface, &lifted, &movable, &lifting)
        })
        .grow(1.0)
        .fill_width(),
    )
}

fn lift(
    event: &Event,
    ctx: &mut EventCtx<'_>,
    surface: &Surface<'_>,
    entries: &[Arc<Entry>],
    movable: &HashSet<ShareId>,
    lifting: &Cell<Option<Lift>>,
) -> bool {
    match *event {
        Event::PointerPressed {
            button: PointerButton::Primary,
            position,
            ..
        } => {
            let held = surface.at(position).filter(|index| {
                entries
                    .get(*index)
                    .is_some_and(|entry| movable.contains(&entry.share))
            });
            lifting.set(held.map(|index| Lift {
                index,
                at: position,
            }));
            false
        }
        Event::PointerMoved(position) => {
            let Some(held) = lifting.get() else {
                return false;
            };
            if position.distance(held.at) <= DRAG_SLOP {
                return false;
            }
            lifting.set(None);
            let Some(entry) = entries.get(held.index) else {
                return false;
            };
            ctx.release_pointer();
            let icon = drag_chip(ctx.theme().clone(), symbol(entry.item_type), &entry.title);
            ctx.start_drag(DragStart::new(carry::offer(entry), icon).actions(DragActions::MOVE));
            ctx.set_handled();
            true
        }
        Event::PointerReleased { .. } | Event::PointerCancelled => {
            lifting.set(None);
            false
        }
        _ => false,
    }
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
