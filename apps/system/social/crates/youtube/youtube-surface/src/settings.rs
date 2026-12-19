use rikka_app::prelude::*;
use rikka_types::Choice;
use rikka_widgets::{column, row};
use youtube_api::{OwnedChannel, PageId};
use youtube_preferences::Quality;
use youtube_sponsorblock::Category;

use crate::account::Session;
use crate::controls::{category_color, category_label};
use crate::pictures::round;
use crate::tube::Tube;

const PICKER: f32 = 200.0;

fn quality_label(quality: Quality) -> Label {
    match quality.ceiling() {
        Some(tier) => Label::from(format!("{tier}p")),
        None => tr!("youtube.settings.quality-highest"),
    }
}

pub(crate) fn view(tube: &Tube) -> Element {
    let preferences = &tube.preferences;
    let chosen = Quality::ALL
        .iter()
        .position(|quality| *quality == preferences.quality());
    let skipped = preferences.skipped();
    let downloads = preferences.downloads().map_or_else(
        || tr!("youtube.settings.downloads-default"),
        |folder| Label::from(folder.display().to_string()),
    );
    let categories: Vec<Element> = Category::ALL
        .into_iter()
        .filter(|category| *category != Category::Highlight)
        .map(|category| {
            let on = skipped.contains(&category);
            field(
                category_label(category),
                row! {
                    container(spacer()).size(Length::px(12.0), Length::px(12.0)).radius(6.0).background(category_color(category));
                    switch(on).on_toggle(move |tube: &mut Tube, on: bool| tube.preferences.set_skipped(category, on));
                }
                .gap(Space::SNUG)
                .align_items(Align::Center),
            )
            .dimmed(!preferences.sponsorblock())
            .any()
        })
        .collect();
    page([
        section(tr!("youtube.settings.account"), account(tube)).any(),
        section(
            tr!("youtube.settings.playback"),
            column! {
                field(
                    tr!("youtube.settings.quality"),
                    dropdown(chosen)
                        .options(Quality::ALL.iter().map(|quality| quality_label(*quality)))
                        .on_select(|tube: &mut Tube, index: usize| {
                            if let Some(quality) = Quality::ALL.get(index) {
                                tube.preferences.set_quality(*quality);
                            }
                        })
                        .width(PICKER),
                );
                field(
                    tr!("youtube.settings.autoplay"),
                    switch(preferences.autoplay()).on_toggle(|tube: &mut Tube, on: bool| tube.preferences.set_autoplay(on)),
                );
                field(
                    tr!("youtube.settings.captions"),
                    switch(preferences.captions()).on_toggle(|tube: &mut Tube, on: bool| tube.preferences.set_captions(on)),
                );
                field(
                    tr!("youtube.settings.theater"),
                    switch(preferences.theater()).on_toggle(|tube: &mut Tube, on: bool| tube.preferences.set_theater(on)),
                );
            }
            .gap(Space::SNUG),
        )
        .any(),
        section(
            tr!("youtube.settings.sponsorblock"),
            column! {
                field(
                    tr!("youtube.settings.sponsorblock-on"),
                    switch(preferences.sponsorblock()).on_toggle(|tube: &mut Tube, on: bool| tube.preferences.set_sponsorblock(on)),
                );
                text(tr!("youtube.settings.sponsorblock-about")).caption().muted();
                column_of(categories).gap(Space::SNUG);
            }
            .gap(Space::SNUG),
        )
        .any(),
        section(
            tr!("youtube.settings.history"),
            column! {
                field(
                    tr!("youtube.settings.history-on"),
                    switch(preferences.history()).on_toggle(|tube: &mut Tube, on: bool| tube.preferences.set_history(on)),
                );
                row! {
                    button(text(tr!("youtube.library.clear-history")))
                        .secondary()
                        .on_press(|tube: &mut Tube| {
                            tube.library.clear_history();
                            tube.save_library();
                            tube.notify(tr!("youtube.settings.cleared").to_string());
                        });
                    button(text(tr!("youtube.settings.clear-searches")))
                        .secondary()
                        .on_press(|tube: &mut Tube| {
                            tube.library.clear_searches();
                            tube.save_library();
                            tube.notify(tr!("youtube.settings.cleared").to_string());
                        });
                }
                .gap(Space::SNUG);
            }
            .gap(Space::SNUG),
        )
        .any(),
        section(
            tr!("youtube.settings.downloads"),
            field(
                downloads,
                button(text(tr!("youtube.settings.choose"))).secondary().on_press(|tube: &mut Tube| tube.choose_downloads()),
            ),
        )
        .any(),
    ])
    .fill()
    .any()
}

fn account(tube: &Tube) -> Element {
    match &tube.session {
        Session::SignedIn {
            account,
            roster,
            switching,
            ..
        } => column! {
            motion::swap(account.name.clone(), row! {
                round(&account.avatar, &account.name, 40.0);
                column! {
                    text(account.name.clone()).label().semibold();
                    account.handle.clone().map(|handle| text(handle).caption().muted());
                }
                .gap(Space::HAIR)
                .grow(1.0);
                button(text(tr!("youtube.account.sign-out")))
                    .secondary()
                    .on_press(|tube: &mut Tube| tube.sign_out());
            }
            .gap(Space::NORMAL)
            .align_items(Align::Center)
            .fill_width());
            (roster.len() > 1).then(|| motion::unfold("youtube-channels", channels(roster, tube.acting_page(), *switching)));
        }
        .gap(Space::NORMAL)
        .fill_width()
        .any(),
        Session::Connecting => spinner().any(),
        Session::Guest => row! {
            text(tr!("youtube.account.guest")).label().muted().grow(1.0);
            button(text(tr!("youtube.account.sign-in")))
                .primary()
                .on_press(|tube: &mut Tube| tube.sign_in());
        }
        .gap(Space::NORMAL)
        .align_items(Align::Center)
        .fill_width()
        .any(),
    }
}

fn channels(roster: &[OwnedChannel], acting: Option<&PageId>, switching: bool) -> Element {
    let mut rows = vec![
        text(tr!("youtube.account.channels"))
            .caption()
            .muted()
            .any(),
    ];
    rows.extend(roster.iter().map(|channel| {
        let page = channel.page.clone();
        let detail = channel.handle.clone().or_else(|| channel.byline.clone());
        radio(channel.page.as_ref() == acting)
            .label(
                row! {
                    round(&channel.avatar, &channel.name, 32.0);
                    column! {
                        text(channel.name.clone()).label();
                        detail.map(|detail| text(detail).caption().muted());
                    }
                    .gap(Space::HAIR);
                }
                .gap(Space::SNUG)
                .align_items(Align::Center),
            )
            .enabled(!switching)
            .on_select(move |tube: &mut Tube| tube.switch_channel(page.clone()))
            .any()
    }));
    column_of(rows).gap(Space::SNUG).fill_width().any()
}

impl Tube {
    pub(crate) fn choose_downloads(&mut self) {
        let parent = rikka_ui::window_identifier();
        let title = tr!("youtube.settings.downloads").to_string();
        spawn_blocking(
            move || {
                rikka_dialog::Chooser::open(title)
                    .directory(true)
                    .parent(parent)
                    .run()
            },
            |tube: &mut Tube, chosen: rikka_dialog::Result<rikka_dialog::ChooserResponse>| {
                match chosen {
                    Ok(rikka_dialog::ChooserResponse::Files(files)) => {
                        if let Some(folder) = files.first() {
                            tube.preferences.set_downloads(folder);
                        }
                    }
                    Ok(rikka_dialog::ChooserResponse::Cancelled) => skip_view(),
                    Err(error) => {
                        tracing::warn!("failed to choose a folder: {error}");
                        skip_view();
                    }
                }
            },
        );
    }
}
