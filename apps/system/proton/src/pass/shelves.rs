use std::sync::Arc;

use proton_vaults::Location;
use rikka_app::prelude::*;
use rikka_ui::{DragAction, DragOffer, hash_of};
use rikka_widgets::{column, drop_zone, row, twistie};

use crate::pass::{Pass, Popup, Row, carry, marks, sheet};
use crate::{pane, wording};

const SHELF: f32 = 36.0;
const DIVIDER: f32 = 9.0;
const INDENT: f32 = 14.0;
const TWISTY: f32 = 22.0;
const BADGE: f32 = 26.0;
const NEW: &str = "proton-pass-new";

struct Shelved {
    at: Option<Location>,
    name: Label,
    mark: (MaterialSymbol, Color),
    count: Option<usize>,
    depth: usize,
    nested: bool,
    open: bool,
    menu: bool,
    drops: bool,
    name_key: u64,
}

pub(crate) fn view(vault: &Pass, rows: Vec<Row>, chosen: usize) -> impl View {
    let shelves = Arc::new(shelved(vault, rows));
    let reached = Arc::clone(&shelves);
    let named = Arc::clone(&shelves);
    let count = shelves.len();

    column! {
        container(
            row! {
                button(pane::labelled(MaterialSymbol::ADD, tr!("proton.pass.new-item")))
                    .primary()
                    .small()
                    .enabled(vault.vaults().vaults().iter().any(|vault| vault.writable))
                    .on_press(|vault: &mut Pass| vault.popped(Some(Popup::New)))
                    .grow(1.0)
                    .build()
                    .keyed(NEW);
                button(icon(MaterialSymbol::ADD_MODERATOR).extent(Length::px(15.0)))
                    .ghost()
                    .small()
                    .icon_only()
                    .on_press(|vault: &mut Pass| vault.write_vault())
                    .tooltip(tr!("proton.pass.vault-new"));
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width(),
        )
        .padding(Inset::xy(12.0, 12.0))
        .fill_width();
        lazy_column(count, move |slot| match &shelves[slot.index] {
            Some(shelved) => shelf(shelved, slot.selected),
            None => container(rule()).center().height(DIVIDER).fill_width().build(),
        })
        .estimate(SHELF)
        .gap(Space::HAIR)
        .padding(Inset::xy(8.0, 0.0))
        .selected(chosen)
        .lit(true)
        .reachable(move |at| reached[at].is_some())
        .named(move |at| match &named[at] {
            Some(shelved) => shelved.name_key,
            None => hash_of("divider"),
        })
        .on_select(|vault: &mut Pass, at: usize| vault.shelve(at))
        .grow(1.0)
        .fill_width();
    }
    .width(pane::SIDEBAR)
    .fill_height()
}

pub(crate) fn new_anchor() -> Anchor {
    Anchor::below(NEW).offset(0.0, 4.0)
}

fn shelved(vault: &Pass, rows: Vec<Row>) -> Vec<Option<Shelved>> {
    let vaults = vault.vaults();
    let filing = vault.folder_access().allowed;

    rows.into_iter()
        .map(|row| match row {
            Row::All => Some(Shelved {
                at: None,
                name: tr!("proton.pass.all-vaults"),
                mark: (MaterialSymbol::SHIELD, palette().accent),
                count: Some(vaults.all()),
                depth: 0,
                nested: false,
                open: false,
                menu: false,
                drops: false,
                name_key: hash_of("all-vaults"),
            }),
            Row::Divider => None,
            Row::Trash => Some(Shelved {
                at: None,
                name: tr!("proton.pass.trash"),
                mark: (MaterialSymbol::DELETE, palette().text_muted),
                count: Some(vaults.trashed()),
                depth: 0,
                nested: false,
                open: false,
                menu: false,
                drops: false,
                name_key: hash_of("trash"),
            }),
            Row::Shelf(shelf) => {
                let item_vault = vaults.vault(&shelf.at.share)?;
                let writable = item_vault.writable;
                let (name, mark, count) = match vaults.folder(&shelf.at) {
                    Some(folder) => (
                        Label::from(folder.name.as_str()),
                        sheet::folder_mark(),
                        None,
                    ),
                    None => (
                        Label::from(item_vault.name.as_str()),
                        (
                            marks::symbol_of(item_vault.icon),
                            marks::shade_of(item_vault.color),
                        ),
                        Some(vaults.count(&shelf.at.share)),
                    ),
                };
                Some(Shelved {
                    name,
                    mark,
                    count,
                    depth: shelf.depth,
                    nested: shelf.nested,
                    open: shelf.open,
                    menu: shelf.at.is_vault() || writable,
                    drops: writable && (shelf.at.is_vault() || filing),
                    name_key: hash_of(("shelf", &shelf.at)),
                    at: Some(shelf.at),
                })
            }
        })
        .collect()
}

fn shelf(shelved: &Shelved, chosen: bool) -> Element {
    let (symbol, tint) = shelved.mark;
    let at = shelved.at.clone();
    let in_tree = at.is_some();
    let folder = at.as_ref().is_some_and(|at| !at.is_vault());

    let content = container(
        row! {
            if shelved.depth > 0 {
                spacer().width(shelved.depth as f32 * INDENT);
            }
            if let Some(toggled) = at.clone().filter(|_| shelved.nested) {
                button(twistie(shelved.open, 10.0, palette().text_muted))
                    .ghost()
                    .small()
                    .icon_only()
                    .on_press(move |vault: &mut Pass| vault.toggle(&toggled))
                    .width(TWISTY);
            } else if in_tree {
                spacer().width(TWISTY);
            }
            match folder {
                true => icon(match shelved.open {
                    true => MaterialSymbol::FOLDER_OPEN,
                    false => symbol,
                })
                .extent(Length::px(18.0))
                .color(match chosen {
                    true => palette().accent,
                    false => tint,
                })
                .any(),
                false => marks::badge(symbol, tint, BADGE).any(),
            };
            text(shelved.name.clone())
                .label()
                .color(match chosen {
                    true => palette().accent,
                    false => palette().text,
                })
                .no_wrap()
                .grow(1.0);
            if let Some(count) = shelved.count {
                text(wording::count(count)).caption().muted().no_wrap();
            }
            if let Some(menued) = at.clone().filter(|_| shelved.menu) {
                let key = menu_key(&menued);
                let named = match menued.is_vault() {
                    true => tr!("proton.pass.vault-options"),
                    false => tr!("proton.pass.folder-options"),
                };
                button(icon(MaterialSymbol::MORE_VERT).extent(Length::px(14.0)))
                    .ghost()
                    .small()
                    .icon_only()
                    .on_press(move |vault: &mut Pass| {
                        vault.popped(Some(Popup::Shelf(menued.clone())));
                    })
                    .tooltip(named)
                    .keyed(key);
            }
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width(),
    )
    .padding(Inset::xy(8.0, 0.0))
    .center()
    .height(SHELF)
    .fill_width();

    match at.filter(|_| shelved.drops) {
        Some(target) => drop_zone(content)
            .accepts(carry::accepts)
            .on_drop(move |vault: &mut Pass, offer: DragOffer, _: DragAction| {
                vault.drop_onto(target.clone(), offer);
            })
            .height(SHELF)
            .fill_width()
            .build(),
        None => content.build(),
    }
}

fn menu_key(at: &Location) -> u64 {
    hash_of(("proton-pass-shelf-menu", at))
}

pub(crate) fn shelf_menu(vault: &Pass, at: &Location) -> Element {
    let vaults = vault.vaults();
    let access = vault.folder_access();
    let writable = vaults.vault(&at.share).is_some_and(|vault| vault.writable);
    let limit = vaults
        .folders(&at.share)
        .and_then(|tree| tree.creation_block(at.folder.as_ref(), access.limits));
    let creatable = writable && access.allowed && limit.is_none();
    let reason = match (writable, access.allowed, limit) {
        (false, _, _) => Some(tr!("proton.pass.view-only")),
        (true, false, _) => Some(tr!("proton.pass.plan-folders")),
        (true, true, Some(limit)) => Some(sheet::limit_reason(limit)),
        (true, true, None) => None,
    };

    let mut items: Vec<MenuItem> = Vec::new();
    match at.is_vault() {
        true => {
            let share = at.share.clone();
            items.push(
                menu_item(tr!("proton.pass.edit-vault"))
                    .icon(MaterialSymbol::EDIT)
                    .on_press(move |vault: &mut Pass| vault.edit_vault(&share)),
            );
            let parent = at.clone();
            items.push(
                menu_item(tr!("proton.pass.new-folder"))
                    .icon(MaterialSymbol::CREATE_NEW_FOLDER)
                    .enabled(creatable)
                    .on_press(move |vault: &mut Pass| vault.begin_folder(parent.clone())),
            );
        }
        false => {
            let parent = at.clone();
            items.push(
                menu_item(tr!("proton.pass.new-subfolder"))
                    .icon(MaterialSymbol::CREATE_NEW_FOLDER)
                    .enabled(creatable)
                    .on_press(move |vault: &mut Pass| vault.begin_folder(parent.clone())),
            );
            let renamed = at.clone();
            items.push(
                menu_item(tr!("proton.pass.rename"))
                    .icon(MaterialSymbol::EDIT)
                    .enabled(access.allowed)
                    .on_press(move |vault: &mut Pass| vault.begin_rename(renamed.clone())),
            );
            let relocated = at.clone();
            items.push(
                menu_item(tr!("proton.pass.folder-move"))
                    .icon(MaterialSymbol::DRIVE_FILE_MOVE)
                    .enabled(access.allowed)
                    .on_press(move |vault: &mut Pass| vault.begin_relocate(relocated.clone())),
            );
            if vaults.has_filed(at) {
                let from = at.clone();
                items.push(
                    menu_item(tr!("proton.pass.move-all"))
                        .icon(MaterialSymbol::MOVE_ITEM)
                        .on_press(move |vault: &mut Pass| vault.begin_move_all(from.clone())),
                );
            }
            items.push(menu_separator());
            let dropped = at.clone();
            items.push(
                menu_item(tr!("proton.pass.folder-delete"))
                    .icon(MaterialSymbol::DELETE)
                    .on_press(move |vault: &mut Pass| vault.begin_delete(dropped.clone())),
            );
        }
    }
    if let Some(reason) = reason {
        items.push(menu_separator());
        items.push(menu_header(reason));
    }

    menu()
        .items(items)
        .on_dismiss(|vault: &mut Pass| vault.popped(None))
        .build()
        .anchored(Anchor::below(menu_key(at)).offset(0.0, 4.0))
}
