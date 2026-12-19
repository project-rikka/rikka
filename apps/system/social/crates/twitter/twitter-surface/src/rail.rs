use std::rc::Rc;

use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use twitter_core::SavedAccount;

use crate::app::{Breadth, Twitter};
use crate::desk::{destination_label, destination_symbol};
use crate::navigation::Destination;
use crate::{brand, pictures};

const WIDE: f32 = 260.0;
const COMPACT: f32 = 88.0;
const ITEM: f32 = 52.0;
const ICON: f32 = 26.0;
const FACE: f32 = 40.0;

pub(crate) fn view(twitter: &Twitter) -> Element {
    let wide = twitter.breadth() == Breadth::Wide;
    let selected = twitter.nav().destination().and_then(|destination| {
        Destination::ALL
            .iter()
            .position(|known| *known == destination)
    });
    let badges = twitter.badges();
    let counts: Rc<[u64]> = Destination::ALL
        .iter()
        .map(|destination| match destination {
            Destination::Notifications => badges.notifications,
            Destination::Messages => twitter
                .mail()
                .and_then(crate::chats::Mail::unread)
                .unwrap_or(badges.chats),
            _ => 0,
        })
        .collect();
    let destinations = lazy_column(Destination::ALL.len(), move |slot| {
        let destination = Destination::ALL[slot.index];
        entry(destination, counts[slot.index], wide, slot.selected)
    })
    .uniform(Length::px(ITEM))
    .padding(Inset::xy(Space::NONE, Space::TIGHT))
    .selected(selected)
    .lit(true)
    .on_select(|twitter: &mut Twitter, index: usize| {
        if let Some(destination) = Destination::ALL.get(index) {
            twitter.go(*destination);
        }
    })
    .fill_width()
    .height(ITEM * Destination::ALL.len() as f32 + Space::TIGHT.px() * 2.0);
    let post = match wide {
        true => button(text(tr!("twitter.post-action")).label().bold())
            .primary()
            .large()
            .on_press(Twitter::compose)
            .fill_width()
            .any(),
        false => button(icon(MaterialSymbol::EDIT).extent(Length::px(24.0)))
            .primary()
            .icon_only()
            .large()
            .on_press(Twitter::compose)
            .tooltip(tr!("twitter.post-action"))
            .any(),
    };
    column! {
        container(
            button(icon(brand::mark()).extent(Length::px(30.0)).color(palette().text))
                .ghost()
                .icon_only()
                .large()
                .on_press(|twitter: &mut Twitter| twitter.go(Destination::Home)),
        )
        .padding(Inset::xy(Space::SNUG, Space::SNUG));
        destinations;
        container(post).padding(Inset::xy(Space::SNUG, Space::NORMAL)).fill_width();
        spacer().grow(1.0);
        account(twitter, wide);
    }
    .padding(Inset::xy(Space::SNUG, Space::NORMAL))
    .width(if wide { WIDE } else { COMPACT })
    .fill_height()
    .any()
}

fn entry(destination: Destination, count: u64, wide: bool, selected: bool) -> Element {
    let glyph = icon(destination_symbol(destination))
        .extent(Length::px(ICON))
        .color(palette().text);
    let marked = match count {
        0 => glyph.any(),
        count => badged(
            glyph,
            count_badge(count.min(u64::from(u32::MAX)) as u32).tint(brand::accent()),
        ),
    };
    let body = match wide {
        true => row! {
            marked;
            text(destination_label(destination))
                .heading()
                .weight(if selected { font::BOLD } else { font::REGULAR })
                .no_wrap();
        }
        .gap(Space::LOOSE)
        .align_items(Align::Center)
        .padding(Inset::xy(Space::NORMAL, Space::NONE))
        .height(ITEM)
        .fill_width()
        .any(),
        false => container(marked).center().height(ITEM).fill_width().any(),
    };
    body.tooltip(destination_label(destination)).any()
}

fn account(twitter: &Twitter, wide: bool) -> Element {
    let Some(me) = twitter.me().cloned() else {
        return spacer().any();
    };
    let saved: Vec<SavedAccount> = twitter.saved().to_vec();
    let current = twitter.current_key().map(str::to_owned);
    let face = pictures::face(&me, FACE);
    let chip = match wide {
        true => row! {
            face;
            column! {
                text(me.name.clone()).label().bold().no_wrap();
                text(format!("@{}", me.handle)).caption().muted().no_wrap();
            }
            .grow(1.0);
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
                .on_press(move |twitter: &mut Twitter| twitter.switch_account(key.clone()))
            })
            .collect();
        items.push(menu_separator());
        items.push(
            menu_item(tr!("twitter.accounts.add"))
                .icon(MaterialSymbol::PERSON_ADD)
                .on_press(Twitter::sign_in),
        );
        items.push(
            menu_item(tr!(
                "twitter.accounts.sign-out",
                handle = me.handle.as_str()
            ))
            .icon(MaterialSymbol::LOGOUT)
            .on_press(Twitter::sign_out),
        );
        items
    })
    .ghost()
    .indicator(false)
    .fill_width()
    .any()
}
