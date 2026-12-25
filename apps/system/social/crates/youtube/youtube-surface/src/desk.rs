use rikka_app::prelude::*;
use rikka_web::web_view;
use rikka_widgets::{column, row};

use crate::account::Session;
use crate::controls::{Stage, surface};
use crate::keys;
use crate::nav::Place;
use crate::pictures::round;
use crate::tube::Tube;

pub(crate) const CAPTION: f32 = 48.0;
const LOGO_RED: Color = Color::rgb(1.0, 0.0, 0.2);
const MINI_WIDTH: f32 = 128.0;
const MINI_TITLE: f32 = 220.0;
const NOTICE: f32 = 480.0;

pub(crate) fn framed() -> Element {
    keys::bind(container(component(|tube: &Tube| tube, view)).fill()).any()
}

fn view(tube: &Tube) -> Element {
    if let Some(portal) = &tube.here().portal {
        return column! {
            row! {
                icon(MaterialSymbol::ACCOUNT_CIRCLE).extent(Length::px(20.0)).color(palette().accent);
                text(tr!("youtube.account.page")).label().semibold().grow(1.0);
                button(text(tr!("youtube.account.cancel")))
                    .ghost()
                    .on_press(|tube: &mut Tube| tube.cancel_sign_in());
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .padding(Inset::xy(Space::LOOSE, Space::SNUG))
            .fill_width();
            web_view(portal.session()).grow(1.0).fill_width();
        }
        .fill()
        .any();
    }
    if tube.is_fullscreen() && tube.player.is_some() && tube.here().nav.current().is_watch() {
        return surface(tube, Stage::Page).fill().any();
    }
    let sidebar = crate::sidebar::view(tube);
    let body = column! {
        top_bar(tube);
        row! {
            sidebar;
            page_stack(tube.here().nav.position(), crate::pages::view(tube))
                .named(tube.here().nav.current())
                .grow(1.0)
                .fill_height();
        }
        .grow(1.0)
        .fill_width();
    }
    .fill();
    let mut layers = vec![body.any()];
    if let Some(notice) = notice(tube) {
        layers.push(notice);
    }
    if let Some(suggestions) = crate::search::suggestions(tube) {
        layers.push(suggestions);
    }
    if let Some(bell) = crate::bell::panel(tube) {
        layers.push(bell);
    }
    layers.extend(crate::sidebar::drawer(tube));
    column_of(layers).fill().any()
}

fn notice(tube: &Tube) -> Option<Element> {
    let message = tube.notice.clone()?;
    Some(
        container(
            container(
                row! {
                    text(message).label().grow(1.0).min_width(0.0);
                    button(icon(MaterialSymbol::CLOSE).extent(Length::px(16.0)))
                        .ghost()
                        .icon_only()
                        .small()
                        .on_press(|tube: &mut Tube| tube.dismiss_notice());
                }
                .gap(Space::NORMAL)
                .align_items(Align::Center),
            )
            .padding(Inset::xy(Space::NORMAL, Space::SNUG))
            .background(palette().surface)
            .pane()
            .radius(Corner::Control)
            .border(1.0, palette().outline)
            .max_width(Length::px(NOTICE)),
        )
        .pinned(Pin::BottomStart, Space::LOOSE.px(), Space::LOOSE.px())
        .transition(motion::drift(Edge::Bottom))
        .keyed("youtube-notice")
        .any(),
    )
}

pub(crate) fn mini_player(tube: &Tube) -> Option<Element> {
    let player = tube.player.as_ref()?;
    if tube.showing_view().is_some() || player.video.is_short() {
        return None;
    }
    let video = player.video.clone();
    let playing = player.is_playing();
    Some(
        row! {
            container(surface(tube, Stage::Mini))
                .size(Length::px(MINI_WIDTH), Length::px(MINI_WIDTH * 9.0 / 16.0))
                .radius(Corner::Control)
                .clip_content();
            container(
                column! {
                    text(video.title.clone()).label().semibold().no_wrap();
                    video.channel.as_ref().map(|channel| text(channel.name.clone()).caption().muted().no_wrap());
                }
                .gap(Space::HAIR),
            )
            .on_press(|tube: &mut Tube| tube.reopen_watch())
            .width(MINI_TITLE);
            button(icon(if playing { MaterialSymbol::PAUSE } else { MaterialSymbol::PLAY_ARROW }).extent(Length::px(20.0)))
                .ghost()
                .icon_only()
                .on_press(|tube: &mut Tube| tube.play_pause());
            button(icon(MaterialSymbol::CLOSE).extent(Length::px(20.0)))
                .ghost()
                .icon_only()
                .on_press(|tube: &mut Tube| tube.stop_player())
                .tooltip(tr!("youtube.player.close"));
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .build()
        .keyed("youtube-mini-player"),
    )
}

fn top_bar(tube: &Tube) -> Element {
    let downloads = tube.downloads.active();
    let back = tube.here().nav.can_go_back().then(|| {
        motion::advance(
            "youtube-back",
            button(icon(MaterialSymbol::ARROW_BACK).extent(Length::px(20.0)))
                .ghost()
                .icon_only()
                .small()
                .on_press(Tube::back)
                .tooltip(tr!("youtube.nav.back")),
        )
    });
    row! {
        row! {
            back;
            button(icon(MaterialSymbol::MENU).extent(Length::px(20.0)))
                .ghost()
                .icon_only()
                .small()
                .on_press(|tube: &mut Tube| tube.toggle_menu())
                .tooltip(tr!("youtube.nav.menu"));
            container(logo()).on_press(|tube: &mut Tube| tube.root(Place::Home));
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .width(Length::portion(1.0));
        container(crate::search::field(tube)).center().width(Length::portion(2.0));
        container(
            row! {
                    if downloads > 0 {
                        button(row! {
                            spinner().extent(Length::px(14.0));
                            text(downloads.to_string()).caption().tabular();
                        }
                        .gap(Space::TIGHT)
                        .align_items(Align::Center))
                        .ghost()
                        .small()
                        .on_press(|tube: &mut Tube| tube.root(Place::Downloads))
                        .tooltip(tr!("youtube.nav.downloads"));
                    }
                    if tube.is_signed_in() {
                        crate::bell::button_of(tube);
                    }
                    account_button(tube);
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center),
        )
        .align_x(Align::End)
        .width(Length::portion(1.0));
    }
    .align_items(Align::Center)
    .padding(Inset::xy(Space::SNUG, Space::NONE))
    .height(CAPTION)
    .fill_width()
    .any()
}

fn logo() -> impl View {
    row! {
        icon(MaterialSymbol::SMART_DISPLAY).extent(Length::px(24.0)).color(LOGO_RED).filled();
        text(tr!("youtube.title")).label().bold().tracking(-0.02).no_wrap();
    }
    .gap(Space::HAIR)
    .align_items(Align::Center)
}

fn account_button(tube: &Tube) -> Element {
    match &tube.session {
        Session::SignedIn {
            account,
            roster,
            switching,
            ..
        } => {
            let name = account.name.clone();
            let handle = account.handle.clone();
            let roster = roster.clone();
            let switching = *switching;
            let acting = tube.acting_page().cloned();
            let face = motion::swap(
                account.name.clone(),
                round(&account.avatar, &account.name, 28.0),
            );
            menu_button(face, move || {
                let mut items = vec![menu_header(name.clone())];
                if let Some(handle) = &handle {
                    items.push(menu_header(handle.clone()));
                }
                if roster.len() > 1 {
                    items.extend([
                        menu_separator(),
                        menu_item(tr!("youtube.account.switch"))
                            .icon(MaterialSymbol::SWITCH_ACCOUNT)
                            .enabled(!switching)
                            .items(roster.iter().map(|channel| {
                                let page = channel.page.clone();
                                menu_item(channel.name.clone())
                                    .selected(channel.page == acting)
                                    .on_press(move |tube: &mut Tube| {
                                        tube.switch_channel(page.clone())
                                    })
                            })),
                    ]);
                }
                items.extend([
                    menu_separator(),
                    menu_item(tr!("youtube.nav.settings"))
                        .icon(MaterialSymbol::SETTINGS)
                        .on_press(|tube: &mut Tube| tube.root(Place::Settings)),
                    menu_item(tr!("youtube.account.sign-out"))
                        .icon(MaterialSymbol::LOGOUT)
                        .on_press(|tube: &mut Tube| tube.sign_out()),
                ]);
                items
            })
            .ghost()
            .icon_only()
            .small()
            .indicator(false)
            .any()
        }
        Session::Connecting => spinner().extent(Length::px(18.0)).any(),
        Session::Guest => button(
            row! {
                icon(MaterialSymbol::ACCOUNT_CIRCLE).extent(Length::px(20.0));
                text(tr!("youtube.account.sign-in")).label().semibold();
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center),
        )
        .secondary()
        .small()
        .on_press(|tube: &mut Tube| tube.sign_in())
        .any(),
    }
}
