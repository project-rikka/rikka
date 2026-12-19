use std::rc::Rc;

use pixiv_account::SavedAccount;
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::hub::Pixiv;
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

pub(crate) fn view(pixiv: &Pixiv) -> Element {
    let wide = pixiv.here().is_wide();
    let me = pixiv.me_id();
    let selected = pixiv
        .here()
        .nav
        .root_route()
        .destination(me)
        .filter(|_| pixiv.here().nav.depth() == 1)
        .and_then(|destination| {
            Destination::ALL
                .iter()
                .position(|known| *known == destination)
        });
    let unread = pixiv.here_linked().map_or(0, |linked| *linked.unread);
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
    .on_select(|pixiv: &mut Pixiv, index: usize| {
        if let Some(destination) = Destination::ALL.get(index) {
            pixiv.go(*destination);
        }
    })
    .fill_width()
    .height(ITEM * Destination::ALL.len() as f32);
    let logo = row! {
        icon(brand::mark()).extent(Length::px(28.0)).color(brand::accent());
        if wide {
            text("pixiv").title().bold().color(brand::accent());
        }
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .padding(Inset::xy(Space::NORMAL, Space::SNUG));
    column! {
        container(logo).on_press(|pixiv: &mut Pixiv| pixiv.go(Destination::Home));
        destinations;
        spacer().grow(1.0);
        account(pixiv, wide);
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

fn account(pixiv: &Pixiv, wide: bool) -> Element {
    let Some(me) = pixiv.me().cloned() else {
        return spacer().any();
    };
    let saved: Vec<SavedAccount> = pixiv.saved.to_vec();
    let current = pixiv.current_key().map(str::to_owned);
    let reveal = pixiv.reveals_adult();
    let face = pictures::face(me.avatar.as_deref(), &me.name, FACE);
    let chip = match wide {
        true => row! {
            face;
            column! {
                text(me.name.clone()).label().bold().no_wrap();
                text(format!("@{}", me.account)).caption().muted().no_wrap();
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
                let key = account.key.clone();
                menu_item(format!(
                    "{} (@{})",
                    account.account.name, account.account.handle
                ))
                .selected(current.as_deref() == Some(account.key.as_str()))
                .on_press(move |pixiv: &mut Pixiv| pixiv.switch_account(key.clone()))
            })
            .collect();
        items.push(menu_separator());
        items.push(
            menu_item(tr!("pixiv.preferences.reveal-adult"))
                .icon(MaterialSymbol::VISIBILITY)
                .selected(reveal)
                .on_press(move |pixiv: &mut Pixiv| pixiv.set_reveal_adult(!reveal)),
        );
        items.push(
            menu_item(tr!("pixiv.preferences.folder"))
                .icon(MaterialSymbol::FOLDER)
                .on_press(Pixiv::choose_folder),
        );
        items.push(
            menu_item(tr!("pixiv.accounts.fanbox"))
                .icon(MaterialSymbol::VOLUNTEER_ACTIVISM)
                .on_press(Pixiv::connect_fanbox),
        );
        items.push(menu_separator());
        items.push(
            menu_item(tr!("pixiv.accounts.add"))
                .icon(MaterialSymbol::PERSON_ADD)
                .on_press(Pixiv::sign_in),
        );
        items.push(
            menu_item(tr!("pixiv.accounts.sign-out", name = me.account.as_str()))
                .icon(MaterialSymbol::LOGOUT)
                .on_press(Pixiv::sign_out),
        );
        items
    })
    .ghost()
    .indicator(false)
    .fill_width()
    .any()
}
