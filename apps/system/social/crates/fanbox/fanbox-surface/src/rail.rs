use std::rc::Rc;

use pixiv_account::SavedAccount;
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::hub::Fanbox;
use crate::nav::Destination;
use crate::{brand, pictures};

const WIDE: f32 = 232.0;
const COMPACT: f32 = 76.0;
const ITEM: f32 = 48.0;
const ICON: f32 = 24.0;
const FACE: f32 = 36.0;

pub(crate) fn width(wide: bool) -> f32 {
    match wide {
        true => WIDE,
        false => COMPACT,
    }
}

pub(crate) fn view(fanbox: &Fanbox) -> Element {
    let wide = fanbox.here().is_wide();
    let selected = fanbox
        .here()
        .nav
        .root_route()
        .destination()
        .filter(|_| fanbox.here().nav.depth() == 1)
        .and_then(|destination| {
            Destination::ALL
                .iter()
                .position(|known| *known == destination)
        });
    let unread = fanbox.here_linked().map_or(0, |linked| *linked.unread);
    let counts: Rc<[u32]> = Destination::ALL
        .iter()
        .map(|destination| match destination {
            Destination::Notifications => unread,
            _ => 0,
        })
        .collect();
    let destinations = lazy_column(Destination::ALL.len(), move |slot| {
        entry(
            Destination::ALL[slot.index],
            counts[slot.index],
            wide,
            slot.selected,
        )
    })
    .uniform(Length::px(ITEM))
    .selected(selected)
    .lit(true)
    .on_select(|fanbox: &mut Fanbox, index: usize| {
        if let Some(destination) = Destination::ALL.get(index) {
            fanbox.go(*destination);
        }
    })
    .fill_width()
    .height(ITEM * Destination::ALL.len() as f32);
    let logo = row! {
        icon(brand::mark()).extent(Length::px(28.0)).color(brand::accent());
        if wide {
            text("FANBOX").title().bold();
        }
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .padding(Inset::xy(Space::NORMAL, Space::SNUG));
    column! {
        container(logo).on_press(|fanbox: &mut Fanbox| fanbox.go(Destination::Home));
        destinations;
        spacer().grow(1.0);
        account(fanbox, wide);
    }
    .gap(Space::SNUG)
    .padding(Inset::xy(Space::SNUG, Space::NORMAL))
    .width(width(wide))
    .fill_height()
    .any()
}

fn entry(destination: Destination, count: u32, wide: bool, selected: bool) -> Element {
    let glyph = icon(destination.symbol()).extent(Length::px(ICON));
    let glyph = match selected {
        true => glyph.filled().color(brand::accent()),
        false => glyph.color(palette().text),
    };
    let marked = match count {
        0 => glyph.any(),
        count => badged(glyph, count_badge(count).tint(brand::accent())),
    };
    let body = match wide {
        true => row! {
            marked;
            text(destination.label())
                .label()
                .weight(if selected { font::BOLD } else { font::REGULAR })
                .no_wrap();
        }
        .gap(Space::NORMAL)
        .align_items(Align::Center)
        .padding(Inset::xy(Space::NORMAL, Space::NONE))
        .height(ITEM)
        .fill_width()
        .any(),
        false => container(marked).center().height(ITEM).fill_width().any(),
    };
    body.tooltip(destination.label()).any()
}

fn account(fanbox: &Fanbox, wide: bool) -> Element {
    let Some(key) = fanbox.current_key().map(str::to_owned) else {
        return spacer().any();
    };
    let saved: Vec<SavedAccount> = fanbox.saved.to_vec();
    let Some(me) = saved.iter().find(|saved| saved.key == key).cloned() else {
        return spacer().any();
    };
    let face = pictures::face(me.account.avatar.as_deref(), &me.account.name, FACE);
    let chip = match wide {
        true => row! {
            face;
            column! {
                text(me.account.name.clone()).label().bold().no_wrap();
                text(format!("@{}", me.account.handle)).caption().muted().no_wrap();
            }
            .grow(1.0)
            .min_width(0.0);
            icon(MaterialSymbol::MORE_HORIZ).extent(Length::px(20.0)).color(palette().text_muted);
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width()
        .any(),
        false => face.any(),
    };
    menu_button(chip, move || {
        let mut items: Vec<MenuItem> = saved
            .iter()
            .map(|account| {
                let chosen = account.key.clone();
                menu_item(format!(
                    "{} (@{})",
                    account.account.name, account.account.handle
                ))
                .selected(account.key == key)
                .on_press(move |fanbox: &mut Fanbox| fanbox.switch_account(chosen.clone()))
            })
            .collect();
        items.push(menu_separator());
        items.push(
            menu_item(tr!("fanbox.accounts.add"))
                .icon(MaterialSymbol::PERSON_ADD)
                .on_press(Fanbox::add_account),
        );
        items.push(
            menu_item(tr!(
                "fanbox.accounts.sign-out",
                name = me.account.handle.as_str()
            ))
            .icon(MaterialSymbol::LOGOUT)
            .on_press(Fanbox::sign_out),
        );
        items
    })
    .ghost()
    .indicator(false)
    .fill_width()
    .any()
}
