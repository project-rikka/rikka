use discord_admin::{channel_admin, manage, space_admin};
use discord_conversation::conversation;
use discord_core::ChannelKind;
use discord_hub::account::Scope;
use discord_hub::chat::{Chat, Stage};
use discord_hub::desk::body;
use discord_panels::voice::talk_area;
use discord_panels::{
    banner, friends, member_menu, members, menus, profile, rail, screen, settings, sidebar,
    signing, space_sheet, voice,
};
use discord_voice::InputMode;
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::keys;

const SIGN_IN: usize = 0;
const CONNECTING: usize = 1;
const DESK: usize = 2;
const FULL: usize = 3;

const FRIENDS: usize = 0;
const CONVERSATION: usize = 1;
const STAGE: usize = 2;

const MEMBERS: &str = "discord-members";
const MEMBERS_SHIFT: f32 = 24.0;
const BACK_BALANCE: f32 = 72.0;

pub(crate) fn framed() -> Element {
    keys::bind(container(component(|chat: &Chat| chat, view)).fill()).any()
}

fn view(chat: &Chat) -> Element {
    let (rank, name, page) = match chat.stage() {
        Stage::SignIn => (
            SIGN_IN,
            "sign-in",
            component(|chat: &Chat| chat, signing::view).any(),
        ),
        Stage::Connecting => (
            CONNECTING,
            "connecting",
            component(|chat: &Chat| chat, connecting).any(),
        ),
        Stage::Desk if chat.channel_admin().is_open() => (
            FULL,
            "channel-admin",
            back_bar(
                tr!("discord.channel-admin.title"),
                Chat::close_channel_admin,
                component(|chat: &Chat| chat, channel_admin::view).any(),
            ),
        ),
        Stage::Desk if chat.space_admin().is_open() => (
            FULL,
            "space-admin",
            back_bar(
                tr!("discord.admin.title"),
                Chat::close_space_admin,
                component(|chat: &Chat| chat, admin_desk).any(),
            ),
        ),
        Stage::Desk if chat.settings().is_open() => (
            FULL,
            "settings",
            back_bar(
                tr!("discord.settings.title"),
                Chat::close_settings,
                component(|chat: &Chat| chat, settings::view).any(),
            ),
        ),
        Stage::Desk => (DESK, "desk", component(|chat: &Chat| chat, desk).any()),
    };
    page_stack(rank, page.fill()).named(name).fill().any()
}

fn admin_desk(chat: &Chat) -> Element {
    column_of(std::iter::once(space_admin::view(chat)).chain(member_menu::view(chat)))
        .fill()
        .any()
}

fn desk(chat: &Chat) -> Element {
    let talking = matches!(chat.voice_settings().mode, InputMode::PushToTalk { .. })
        && chat.calls().seat().is_some();
    let columns = match chat.is_thread() {
        true => column! {
            component(|chat: &Chat| chat, banner::view);
            component(|chat: &Chat| chat, conversation::view).grow(1.0).fill_width();
        }
        .background(palette().surface)
        .fill()
        .any(),
        false => row! {
            component(|chat: &Chat| chat, rail::view);
            component(|chat: &Chat| chat, sidebar::view);
            column! {
                component(|chat: &Chat| chat, banner::view);
                component(|chat: &Chat| chat, region).grow(1.0).fill_width();
            }
            .background(palette().surface)
            .grow(1.0)
            .fill_height();
        }
        .fill()
        .any(),
    };
    let mut layers = vec![columns.keyed(body())];
    if chat.profiles().full().is_some() {
        layers.push(profile::scrim());
    }
    if chat.space_sheet().is_open() {
        layers.push(space_sheet::scrim());
    }
    layers.push(component(|chat: &Chat| chat, overlays).any());
    if chat.conversation().overlay().gallery().is_some() {
        layers.push(
            component(|chat: &Chat| chat, conversation::lightbox::view)
                .position(0.0, 0.0)
                .fill()
                .transition(fade())
                .anchored(Anchor::covering(body())),
        );
    }
    let layers = column_of(layers).fill();
    talk_area(talking.then(|| chat.talk_key()), layers)
}

fn region(chat: &Chat) -> Element {
    let (at, page) = pane(chat);
    page_stack(at, page).fill().any()
}

fn pane(chat: &Chat) -> (usize, Element) {
    if chat.screens().stage_shown() {
        return (
            STAGE,
            component(|chat: &Chat| chat, screen::stage_view)
                .fill()
                .any(),
        );
    }
    let Some(linked) = chat.current() else {
        return (CONVERSATION, spacer().fill().any());
    };
    let location = chat.location();
    let Some(channel) = location.channel else {
        return match location.scope {
            Scope::Home => (
                FRIENDS,
                component(|chat: &Chat| chat, friends::view).fill().any(),
            ),
            Scope::Space(_) => (
                CONVERSATION,
                component(|chat: &Chat| chat, conversation::view)
                    .fill()
                    .any(),
            ),
        };
    };
    let listed = chat.conversation().members_shown()
        && chat.here().fits_members()
        && linked.channel(&channel).is_some_and(|channel_info| {
            channel_info.kind.holds_messages() && channel_info.kind != ChannelKind::Voice
        });
    let members = listed.then(|| {
        container(component_with(|chat: &Chat| chat, channel, members::view))
            .fill_height()
            .build()
            .keyed(MEMBERS)
            .transition(fade() + offset(MEMBERS_SHIFT, 0.0))
    });
    (
        CONVERSATION,
        row! {
            component(|chat: &Chat| chat, conversation::view).grow(1.0).fill_height();
            members;
        }
        .fill()
        .any(),
    )
}

fn overlays(chat: &Chat) -> Element {
    let incoming = voice::incoming_view(chat)
        .map(|incoming| incoming.anchored(Anchor::new(body(), AnchorEdge::Center)));
    let mut layers: Vec<Element> = [
        incoming,
        screen::golive_view(chat),
        Some(component(|chat: &Chat| chat, profile::full).any()),
        Some(component(|chat: &Chat| chat, space_sheet::view).any()),
        Some(component(|chat: &Chat| chat, profile::popout).any()),
        member_menu::view(chat),
        menus::view(chat),
    ]
    .into_iter()
    .flatten()
    .collect();
    layers.extend(manage::overlays(chat, body()));
    column_of(layers).any()
}

fn connecting(chat: &Chat) -> Element {
    let name = chat
        .pending_account()
        .map(|saved| saved.account.name.clone())
        .unwrap_or_default();
    container(
        column! {
            match chat.error_message() {
                Some(_) => icon(MaterialSymbol::CLOUD_OFF)
                    .extent(Length::px(40.0))
                    .color(palette().danger)
                    .any(),
                None => spinner().any(),
            };
            text(tr!("discord.connecting.to", name = name.as_str())).heading().semibold();
            if let Some(error_message) = chat.error_message() {
                text(error_message.to_owned())
                    .caption()
                    .danger()
                    .align(TextAlign::Center)
                    .fill_width();
            }
            row! {
                if chat.error_message().is_some() {
                    button(text(tr!("discord.connecting.retry")))
                        .primary()
                        .on_press(|chat: &mut Chat| chat.retry());
                }
                button(text(tr!("discord.connecting.other")))
                    .ghost()
                    .on_press(|chat: &mut Chat| chat.add_account());
            }
            .gap(Space::SNUG);
        }
        .gap(Space::NORMAL)
        .align_items(Align::Center)
        .width(420.0),
    )
    .center()
    .fill()
    .any()
}

fn back_bar(title: Label, back: fn(&mut Chat), page: Element) -> Element {
    column! {
        row! {
            button(
                row! {
                    icon(MaterialSymbol::ARROW_BACK).extent(Length::px(16.0));
                    text(tr!("discord.settings.back")).label();
                }
                .gap(Space::TIGHT)
                .align_items(Align::Center),
            )
            .ghost()
            .small()
            .on_press(back);
            text(title).label().medium().no_wrap().grow(1.0).align(TextAlign::Center);
            spacer().width(BACK_BALANCE);
        }
        .align_items(Align::Center)
        .padding(Inset::xy(Space::SNUG, Space::TIGHT))
        .fill_width();
        page.grow(1.0).fill_width();
    }
    .fill()
    .any()
}
