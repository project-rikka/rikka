use std::ops::RangeInclusive;
use std::sync::Arc;

use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use twitter_core::{MEDIA_LIMIT, POLL_CHOICE_LIMIT, POLL_CHOICES, ReplyAudience, Tweet};

use crate::app::Twitter;
use crate::composer::{Composer, POLL_LENGTHS, Spot};
use crate::posts::{FACE, rich};
use crate::{brand, format, pictures};

const WIDTH: f32 = 600.0;
const PREVIEW: f32 = 120.0;
const SHEET_EDITOR: RangeInclusive<f32> = 96.0..=360.0;
const INLINE_EDITOR: RangeInclusive<f32> = 44.0..=360.0;
const WARNING_LEFT: usize = 20;
const EXCERPT: usize = 280;

pub(crate) fn view() -> Vec<Element> {
    sheet(component(|twitter: &Twitter| twitter, sheet_body))
        .width(WIDTH)
        .centered_on(crate::desk::body())
        .keyed("twitter-composer")
        .on_dismiss(Twitter::close_composer)
        .on_chord(Key::Enter, Modifiers::CONTROL, |twitter: &mut Twitter| {
            twitter.send(Spot::Sheet)
        })
        .with_scrim()
}

pub(crate) fn inline() -> Element {
    container(component(|twitter: &Twitter| twitter, inline_body))
        .on_chord(Key::Enter, Modifiers::CONTROL, |twitter: &mut Twitter| {
            twitter.send(Spot::Home)
        })
        .fill_width()
        .any()
}

fn sheet_body(twitter: &Twitter) -> Element {
    let composer = twitter.composer(Spot::Sheet);
    let placeholder = if composer.reply_to().is_some() {
        tr!("twitter.composer.reply-placeholder")
    } else {
        tr!("twitter.composer.placeholder")
    };
    let editor = editor(composer, Spot::Sheet, placeholder, SHEET_EDITOR).autofocus(true);
    column! {
        row! {
            button(icon(MaterialSymbol::CLOSE).extent(Length::px(20.0)))
                .ghost()
                .icon_only()
                .enabled(!composer.is_sending())
                .on_press(Twitter::close_composer)
                .tooltip(tr!("twitter.close"));
            spacer().grow(1.0);
        }
        .fill_width();
        composer.reply_to().map(replying);
        row! {
            twitter.me().map(|me| pictures::face(me, FACE));
            column! {
                editor;
                collapsible(attachments(composer, Spot::Sheet)).fill_width();
                collapsible(poll_editor(composer, Spot::Sheet)).fill_width();
                composer.quote().map(quote_preview);
            }
            .gap(Space::SNUG)
            .grow(1.0);
        }
        .gap(Space::SNUG)
        .align_items(Align::Start)
        .fill_width();
        if composer.reply_to().is_none() {
            audience_picker(composer.audience(), Spot::Sheet);
        }
        rule();
        tools(twitter, Spot::Sheet);
        collapsible(progress_line(composer)).fill_width();
        error_line(composer);
    }
    .gap(Space::NORMAL)
    .padding(Inset::all(Space::NORMAL))
    .fill_width()
    .any()
}

fn inline_body(twitter: &Twitter) -> Element {
    let composer = twitter.composer(Spot::Home);
    let editor = editor(
        composer,
        Spot::Home,
        tr!("twitter.composer.placeholder"),
        INLINE_EDITOR,
    );
    let audience = (!composer.is_blank()).then(|| audience_picker(composer.audience(), Spot::Home));
    column! {
        row! {
            twitter.me().map(|me| pictures::face(me, FACE));
            column! {
                editor;
                collapsible(attachments(composer, Spot::Home)).fill_width();
                collapsible(poll_editor(composer, Spot::Home)).fill_width();
                collapsible(audience).fill_width();
                tools(twitter, Spot::Home);
                collapsible(progress_line(composer)).fill_width();
                error_line(composer);
            }
            .gap(Space::SNUG)
            .grow(1.0);
        }
        .gap(Space::SNUG)
        .align_items(Align::Start)
        .padding(Inset::xy(Space::NORMAL, Space::SNUG))
        .fill_width();
        rule();
    }
    .fill_width()
    .any()
}

fn editor(
    composer: &Composer,
    spot: Spot,
    placeholder: Label,
    heights: RangeInclusive<f32>,
) -> TextEditor {
    text_editor(composer.draft())
        .placeholder(placeholder)
        .gutter(false)
        .family(Family::SansSerif)
        .font_size(20.0)
        .line_height(28.0)
        .fits_text(heights)
        .on_change(move |twitter: &mut Twitter| twitter.composer_mut(spot).typed())
        .fill_width()
}

fn tools(twitter: &Twitter, spot: Spot) -> Element {
    let composer = twitter.composer(spot);
    let sending = composer.is_sending();
    let ready = composer.draft_value().is_sendable(twitter.post_limit()) && !sending;
    let action = match composer.reply_to() {
        Some(_) => tr!("twitter.reply"),
        None => tr!("twitter.post-action"),
    };
    row! {
        button(icon(MaterialSymbol::IMAGE).extent(Length::px(20.0)).color(brand::accent()))
            .ghost()
            .icon_only()
            .enabled(composer.can_attach() && !sending)
            .on_press(move |twitter: &mut Twitter| twitter.pick_media(spot))
            .tooltip(tr!("twitter.composer.media"));
        button(icon(MaterialSymbol::BALLOT).extent(Length::px(20.0)).color(brand::accent()))
            .ghost()
            .icon_only()
            .enabled(composer.media().is_empty() && !sending)
            .on_press(move |twitter: &mut Twitter| twitter.composer_mut(spot).toggle_poll())
            .tooltip(tr!("twitter.composer.poll"));
        spacer().grow(1.0);
        counter(composer.length(), twitter.post_limit());
        button(text(action).label().bold())
            .primary()
            .enabled(ready)
            .loading(sending)
            .on_press(move |twitter: &mut Twitter| twitter.send(spot));
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width()
    .any()
}

fn progress_line(composer: &Composer) -> Option<Element> {
    composer.progress().map(|upload| {
        let share = if upload.total == 0 { 0.0 } else { upload.sent as f32 / upload.total as f32 };
        column! {
            text(tr!("twitter.composer.uploading", number = (upload.index + 1) as i64)).caption().muted();
            progress(share).color(brand::accent()).fill_width();
        }
        .gap(Space::HAIR)
        .fill_width()
        .any()
    })
}

fn error_line(composer: &Composer) -> Option<Element> {
    composer
        .error_message()
        .map(|error| text(error.to_owned()).caption().danger().fill_width().any())
}

fn replying(parent: &Arc<Tweet>) -> Element {
    row! {
        pictures::face(&parent.author, FACE);
        column! {
            row! {
                text(parent.author.name.clone()).label().bold().no_wrap();
                text(format!("@{} · {}", parent.author.handle, format::since(parent.created_at))).label().muted().no_wrap();
            }
            .gap(Space::TIGHT);
            text(rikka_format::truncate(parent.text.text(), EXCERPT).into_owned()).label();
            row! {
                text(tr!("twitter.post.replying-to")).label().muted();
                text(format!("@{}", parent.author.handle)).label().color(brand::accent());
            }
            .gap(Space::TIGHT);
        }
        .gap(Space::TIGHT)
        .grow(1.0);
    }
    .gap(Space::SNUG)
    .fill_width()
    .any()
}

fn quote_preview(quoted: &Arc<Tweet>) -> Element {
    brand::outlined(
        column! {
            row! {
                pictures::face(&quoted.author, 20.0);
                text(quoted.author.name.clone()).label().bold().no_wrap();
                text(format!("@{}", quoted.author.handle)).label().muted().no_wrap();
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center);
            rich(&quoted.text, 15.0, quoted.id.get());
        }
        .gap(Space::TIGHT)
        .fill_width(),
    )
    .fill_width()
    .any()
}

fn attachments(composer: &Composer, spot: Spot) -> Option<Element> {
    let media = composer.media();
    if media.is_empty() {
        return None;
    }
    let tiles = media.iter().enumerate().map(|(index, picked)| {
        let placeholder = |symbol: Option<MaterialSymbol>| {
            container(symbol.map(|symbol| {
                icon(symbol)
                    .extent(Length::px(40.0))
                    .color(palette().text_muted)
            }))
            .center()
            .background(palette().surface_variant)
            .size(Length::px(PREVIEW), Length::px(PREVIEW))
            .any()
        };
        let preview = match picked.video {
            true => placeholder(Some(MaterialSymbol::MOVIE)),
            false => pictures::local(&picked.path).map_or_else(
                || placeholder(None),
                |picture| {
                    picture
                        .image()
                        .fit(ImageFit::Cover)
                        .size(Length::px(PREVIEW), Length::px(PREVIEW))
                        .any()
                },
            ),
        };
        let alt = composer.alt(index).map(|alt| {
            text_field(alt)
                .placeholder(tr!("twitter.composer.alt"))
                .control_size(ControlSize::Small)
                .width(PREVIEW)
        });
        column! {
            column_of([
                container(preview).radius(Corner::Panel).clip_content().any(),
                button(icon(MaterialSymbol::CLOSE).extent(Length::px(16.0)).color(Color::WHITE))
                    .icon_only()
                    .small()
                    .secondary()
                    .on_press(move |twitter: &mut Twitter| twitter.composer_mut(spot).detach(index))
                    .tooltip(tr!("twitter.composer.remove"))
                    .position(PREVIEW - 32.0, 4.0)
                    .any(),
            ]);
            alt;
        }
        .gap(Space::TIGHT)
        .any()
    });
    Some(
        column! {
            row_of(tiles).gap(Space::SNUG).wrap_items();
            text(tr!("twitter.composer.media-count", count = media.len() as i64, limit = MEDIA_LIMIT as i64))
                .caption()
                .muted();
        }
        .gap(Space::TIGHT)
        .fill_width()
        .any(),
    )
}

fn poll_editor(composer: &Composer, spot: Spot) -> Option<Element> {
    if !composer.has_poll() {
        return None;
    }
    let choices = composer
        .choices()
        .iter()
        .enumerate()
        .map(|(index, choice)| {
            text_field(choice)
                .placeholder(tr!("twitter.composer.choice", number = (index + 1) as i64))
                .max_len(POLL_CHOICE_LIMIT)
                .fill_width()
                .any()
        });
    let chosen = POLL_LENGTHS
        .iter()
        .position(|minutes| *minutes == composer.poll_minutes())
        .unwrap_or(2);
    Some(
        brand::outlined(
            column! {
                column_of(choices).gap(Space::SNUG).fill_width();
                row! {
                    if composer.choices().len() < *POLL_CHOICES.end() {
                        button(text(tr!("twitter.composer.add-choice")))
                            .ghost()
                            .on_press(move |twitter: &mut Twitter| twitter.composer_mut(spot).add_choice());
                    }
                    spacer().grow(1.0);
                    text(tr!("twitter.composer.poll-length")).caption().muted();
                    dropdown(chosen)
                        .options(POLL_LENGTHS.iter().map(|minutes| poll_length(*minutes)))
                        .on_select(move |twitter: &mut Twitter, index: usize| {
                            if let Some(minutes) = POLL_LENGTHS.get(index) {
                                twitter.composer_mut(spot).set_poll_minutes(*minutes);
                            }
                        })
                        .width(140.0);
                    button(text(tr!("twitter.composer.remove-poll")))
                        .ghost()
                        .on_press(move |twitter: &mut Twitter| twitter.composer_mut(spot).toggle_poll());
                }
                .gap(Space::SNUG)
                .align_items(Align::Center)
                .fill_width();
            }
            .gap(Space::SNUG)
            .fill_width(),
        )
        .fill_width()
        .any(),
    )
}

fn poll_length(minutes: u32) -> Label {
    match minutes {
        0..=59 => tr!("twitter.composer.minutes", count = i64::from(minutes)),
        60..=1439 => tr!("twitter.composer.hours", count = i64::from(minutes / 60)),
        _ => tr!("twitter.composer.days", count = i64::from(minutes / 1440)),
    }
}

fn audience_picker(audience: ReplyAudience, spot: Spot) -> Element {
    let chosen = ReplyAudience::ALL
        .iter()
        .position(|known| *known == audience)
        .unwrap_or(0);
    row! {
        icon(MaterialSymbol::PUBLIC).extent(Length::px(16.0)).color(brand::accent());
        dropdown(chosen)
            .options(ReplyAudience::ALL.iter().map(|audience| audience_label(*audience)))
            .on_select(move |twitter: &mut Twitter, index: usize| {
                if let Some(audience) = ReplyAudience::ALL.get(index) {
                    twitter.composer_mut(spot).set_audience(*audience);
                }
            })
            .width(260.0);
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .any()
}

fn audience_label(audience: ReplyAudience) -> Label {
    match audience {
        ReplyAudience::Everyone => tr!("twitter.composer.audience.everyone"),
        ReplyAudience::Following => tr!("twitter.composer.audience.following"),
        ReplyAudience::Verified => tr!("twitter.composer.audience.verified"),
        ReplyAudience::Mentioned => tr!("twitter.composer.audience.mentioned"),
    }
}

fn counter(length: usize, limit: usize) -> Option<Element> {
    if length == 0 {
        return None;
    }
    let share = (length as f32 / limit as f32).min(1.0);
    let left = limit as i64 - length as i64;
    let tint = if left < 0 {
        palette().danger
    } else if left <= WARNING_LEFT as i64 {
        brand::gold()
    } else {
        brand::accent()
    };
    Some(
        row! {
            if left <= WARNING_LEFT as i64 {
                text(left.to_string()).caption().color(tint).tabular();
            }
            gauge(share).color(tint).extent(Length::px(24.0));
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .any(),
    )
}
