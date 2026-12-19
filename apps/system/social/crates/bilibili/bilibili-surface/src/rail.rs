use std::rc::Rc;

use bilibili_client::SavedAccount;
use rikka_app::prelude::*;
use rikka_dialog::{Chooser, ChooserResponse};
use rikka_widgets::{column, row};

use crate::hub::Bili;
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

pub(crate) fn view(bili: &Bili) -> Element {
    let wide = bili.here().is_wide();
    let selected = bili
        .here()
        .nav
        .root_route()
        .destination()
        .filter(|_| bili.here().nav.depth() == 1)
        .and_then(|destination| {
            Destination::ALL
                .iter()
                .position(|known| *known == destination)
        });
    let linked = bili.here_linked();
    let unread = linked.map(|linked| *linked.unread).unwrap_or_default();
    let chats: u32 = linked
        .map(|linked| {
            linked
                .conversations
                .iter()
                .filter(|conversation| !conversation.muted)
                .map(|conversation| conversation.unread)
                .sum()
        })
        .unwrap_or_default();
    let downloads = bili.active_downloads() as u32;
    let counts: Rc<[u32]> = Destination::ALL
        .iter()
        .map(|destination| match destination {
            Destination::Notices => unread.replies + unread.mentions + unread.likes,
            Destination::Messages => chats,
            Destination::Downloads => downloads,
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
    .on_select(|bili: &mut Bili, index: usize| {
        if let Some(destination) = Destination::ALL.get(index) {
            bili.go_to(*destination);
        }
    })
    .fill_width()
    .height(ITEM * Destination::ALL.len() as f32);
    let logo = row! {
        icon(brand::mark()).extent(Length::px(28.0)).color(brand::accent());
        if wide {
            text("bilibili").title().bold().color(brand::accent());
        }
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .padding(Inset::xy(Space::NORMAL, Space::SNUG));
    column! {
        container(logo).on_press(|bili: &mut Bili| bili.go_to(Destination::Home));
        destinations;
        spacer().grow(1.0);
        account(bili, wide);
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

fn account(bili: &Bili, wide: bool) -> Element {
    let me = bili.me().cloned();
    let saved: Vec<SavedAccount> = bili.saved.to_vec();
    let current = bili.current_key().map(str::to_owned);
    bili.chosen.read();
    let history = bili.preferences.choices.history;
    let (face, name, detail) = match &me {
        Some(me) => (
            pictures::face(&me.face, &me.name, FACE).any(),
            me.name.clone(),
            tr!("bilibili.accounts.level", level = i64::from(me.level)).to_string(),
        ),
        None => (
            avatar(String::new()).extent(FACE).any(),
            tr!("bilibili.accounts.guest").to_string(),
            tr!("bilibili.accounts.sign-in").to_string(),
        ),
    };
    let chip = match wide {
        true => row! {
            face;
            column! {
                text(name).label().bold().no_wrap();
                text(detail).caption().muted().no_wrap();
            }
            .grow(1.0)
            .min_width(0.0);
            icon(MaterialSymbol::MORE_HORIZ).extent(Length::px(20.0)).color(palette().text_muted);
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width()
        .any(),
        false => face,
    };
    let signed_in = me.is_some();
    let my_name = me.as_ref().map(|me| me.name.clone()).unwrap_or_default();
    let my_mid = me.as_ref().map(|me| me.mid);
    menu_button(chip, move || {
        let mut items: Vec<MenuItem> = saved
            .iter()
            .map(|account| {
                let key = account.key.clone();
                menu_item(account.account.name.clone())
                    .selected(current.as_deref() == Some(account.key.as_str()))
                    .on_press(move |bili: &mut Bili| bili.switch_account(Some(key.clone())))
            })
            .collect();
        items.push(
            menu_item(tr!("bilibili.accounts.guest"))
                .selected(current.is_none())
                .on_press(|bili: &mut Bili| bili.switch_account(None)),
        );
        items.push(menu_separator());
        if let Some(mid) = my_mid {
            items.push(
                menu_item(tr!("bilibili.accounts.profile"))
                    .icon(MaterialSymbol::PERSON)
                    .on_press(move |bili: &mut Bili| {
                        bili.go(crate::nav::Route::User {
                            mid,
                            tab: crate::nav::UserTab::Videos(bilibili_api::SpaceOrder::Newest),
                        })
                    }),
            );
        }
        items.push(
            menu_item(tr!("bilibili.preferences.history"))
                .icon(MaterialSymbol::HISTORY)
                .selected(history)
                .on_press(|bili: &mut Bili| {
                    bili.change_preferences(|choices| choices.history = !choices.history)
                }),
        );
        items.push(
            menu_item(tr!("bilibili.preferences.folder"))
                .icon(MaterialSymbol::FOLDER)
                .on_press(Bili::choose_folder),
        );
        items.push(menu_separator());
        items.push(
            menu_item(tr!("bilibili.accounts.add"))
                .icon(MaterialSymbol::PERSON_ADD)
                .on_press(Bili::sign_in),
        );
        if signed_in {
            items.push(
                menu_item(tr!("bilibili.accounts.sign-out", name = my_name.as_str()))
                    .icon(MaterialSymbol::LOGOUT)
                    .on_press(Bili::sign_out),
            );
        }
        items
    })
    .ghost()
    .indicator(false)
    .fill_width()
    .any()
}

impl Bili {
    pub(crate) fn choose_folder(&mut self) {
        let parent = window_identifier();
        let current = self.preferences.folder();
        spawn_blocking(
            move || {
                Chooser::open(tr!("bilibili.preferences.folder").to_string())
                    .parent(parent)
                    .directory(true)
                    .current_folder(current)
                    .run()
                    .map_err(|error| error.to_string())
            },
            |bili: &mut Bili, chosen: Result<ChooserResponse, String>| match chosen {
                Ok(ChooserResponse::Files(paths)) => match paths.into_iter().next() {
                    Some(folder) => {
                        bili.change_preferences(|choices| choices.folder = Some(folder))
                    }
                    None => skip_view(),
                },
                Ok(ChooserResponse::Cancelled) => skip_view(),
                Err(error) => bili.tell(error),
            },
        );
    }
}
