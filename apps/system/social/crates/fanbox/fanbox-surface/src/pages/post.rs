use std::sync::Arc;

use fanbox_api::{Address, Article, Comment, File, Image, Piece, PostId};
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use super::cards::{fee_chip, follow_button};
use super::{content_width, failure, framed, waiting};
use crate::actions::{Saving, every_saving};
use crate::hub::Fanbox;
use crate::nav::{CreatorTab, Route};
use crate::rich::rich;
use crate::{brand, format, pictures};
use social_surface::Loadable;

const MOST_TEXT: f32 = 760.0;
const TEXT: f32 = 16.0;
const FACE: f32 = 40.0;
const COMMENT_FACE: f32 = 32.0;
const REPLY_INDENT: f32 = 44.0;

pub(crate) fn view(fanbox: &Fanbox, id: &PostId) -> Element {
    let feeds = fanbox.here().feeds.seen();
    let article = match feeds.articles.get(id) {
        Some(Loadable::Ready(article)) => Arc::clone(article),
        Some(Loadable::Failed(error)) => {
            return framed(fanbox, tr!("fanbox.post.title"), failure(error));
        }
        _ => {
            let title = feeds.find_post(id).map_or_else(
                || tr!("fanbox.post.title"),
                |post| Label::from(post.title.clone()),
            );
            return framed(fanbox, title, waiting());
        }
    };
    let width = content_width(fanbox).min(MOST_TEXT);
    let hidden = article.post.adult && !fanbox.is_revealed(id);
    let body = scrollable(
        container(
            column! {
                head(fanbox, &article, width);
                match hidden {
                    true => veil(id),
                    false => content(fanbox, &article, width),
                };
                actions(&article);
                neighbours(&article);
                comments(fanbox, &article);
            }
            .gap(Space::LOOSE)
            .width(width),
        )
        .align_x(Align::Center)
        .padding(Inset::all(Space::LOOSE))
        .fill_width(),
    )
    .place(&fanbox.here().page_place)
    .shows(id.0.clone())
    .fill()
    .any();
    framed(fanbox, article.post.title.clone(), body)
}

fn veil(id: &PostId) -> Element {
    let id = id.clone();
    container(
        column! {
            icon(MaterialSymbol::VISIBILITY_OFF).extent(Length::px(32.0)).color(palette().text_muted);
            text(tr!("fanbox.post.reveal")).label().muted();
        }
        .gap(Space::SNUG)
        .align_items(Align::Center),
    )
    .center()
    .padding(Inset::all(Space::WIDE))
    .background(palette().surface_variant)
    .radius(Corner::Panel)
    .on_press(move |fanbox: &mut Fanbox| fanbox.reveal(id.clone()))
    .fill_width()
    .any()
}

fn head(fanbox: &Fanbox, article: &Arc<Article>, width: f32) -> Element {
    let post = &article.post;
    let creator = post.creator.clone();
    let author = post.author.clone();
    let followed = fanbox
        .here()
        .feeds
        .seen()
        .creators
        .ready(&post.creator)
        .map(|creator| creator.followed);
    let tags: Vec<Element> = post
        .tags
        .iter()
        .map(|tag| text(format!("#{tag}")).caption().color(brand::link()).any())
        .collect();
    let cover = post
        .cover
        .as_deref()
        .filter(|_| !(post.adult && !fanbox.is_revealed(&post.id)))
        .map(|url| {
            pictures::framed(
                fanbox,
                Some(url),
                width,
                width * super::cards::COVER_RATIO,
                12.0,
            )
        });
    column! {
        cover;
        row! {
            fee_chip(post.fee);
            text(format::date(post.published)).caption().muted();
        }
        .gap(Space::SNUG)
        .align_items(Align::Center);
        text(post.title.clone()).display().bold();
        if !tags.is_empty() {
            row_of(tags).gap(Space::SNUG).wrap_items();
        }
        row! {
            container(
                row! {
                    pictures::face(author.icon.as_deref(), &author.name, FACE);
                    text(author.name.clone()).label().semibold().no_wrap();
                }
                .gap(Space::SNUG)
                .align_items(Align::Center),
            )
            .on_press(move |fanbox: &mut Fanbox| {
                fanbox.open(Route::Creator {
                    id: creator.clone(),
                    tab: CreatorTab::Posts,
                })
            })
            .grow(1.0);
            followed.map(|followed| follow_button(author.id.clone(), followed));
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width();
    }
    .gap(Space::SNUG)
    .fill_width()
    .any()
}

fn content(fanbox: &Fanbox, article: &Arc<Article>, width: f32) -> Element {
    if article.pieces.is_empty() && article.post.restricted {
        return locked(article);
    }
    let mut image_index = 0;
    let pieces: Vec<Element> = article
        .pieces
        .iter()
        .enumerate()
        .map(|(index, piece)| match piece {
            Piece::Paragraph(paragraph) => rich(paragraph, TEXT, (&article.post.id.0, index)),
            Piece::Heading(heading) => text(heading.clone()).title().bold().any(),
            Piece::Image(shot) => {
                let shown = image_index;
                image_index += 1;
                picture(fanbox, article, shot, shown, width)
            }
            Piece::File(file) => file_row(article, file),
            Piece::Link { url, title } => link_card(url, title.as_deref()),
        })
        .collect();
    column_of(pieces).gap(Space::NORMAL).fill_width().any()
}

fn locked(article: &Arc<Article>) -> Element {
    let plans = fanbox_api::Address::Plans(article.post.creator.clone()).url();
    let creator = article.post.creator.clone();
    container(
        column! {
            icon(MaterialSymbol::LOCK).extent(Length::px(36.0)).color(brand::accent());
            text(tr!("fanbox.post.locked-title", fee = i64::from(article.post.fee))).heading().bold();
            text(tr!("fanbox.post.locked-lead")).label().muted().align(TextAlign::Center).fill_width();
            row! {
                button(text(tr!("fanbox.post.see-plans")))
                    .secondary()
                    .on_press(move |fanbox: &mut Fanbox| {
                        fanbox.open(Route::Creator { id: creator.clone(), tab: CreatorTab::Plans })
                    });
                button(text(tr!("fanbox.post.support")))
                    .primary()
                    .on_press(move |fanbox: &mut Fanbox| fanbox.open_in_browser(plans.clone()))
                    .tooltip(tr!("fanbox.plan.browser"));
            }
            .gap(Space::SNUG);
        }
        .gap(Space::NORMAL)
        .align_items(Align::Center),
    )
    .padding(Inset::all(Space::WIDE))
    .background(palette().surface)
    .border(1.0, palette().outline)
    .radius(Corner::Panel)
    .fill_width()
    .any()
}

fn picture(
    fanbox: &Fanbox,
    article: &Arc<Article>,
    shot: &Image,
    index: usize,
    width: f32,
) -> Element {
    let aspect = match (shot.width, shot.height) {
        (0, _) | (_, 0) => 1.0,
        (w, h) => w as f32 / h as f32,
    };
    let height = width / aspect;
    let body = match pictures::fetched(fanbox, &shot.thumbnail) {
        Some(bytes) => image(bytes)
            .fit(ImageFit::Contain)
            .size(Length::px(width), Length::px(height))
            .any(),
        None => container(spinner())
            .center()
            .size(Length::px(width), Length::px(height))
            .any(),
    };
    let opened = Arc::clone(article);
    container(body)
        .background(palette().surface_variant)
        .radius(8.0)
        .clip_content()
        .on_press(move |fanbox: &mut Fanbox| fanbox.view_image(Arc::clone(&opened), index))
        .tooltip(tr!("fanbox.viewer.open"))
        .any()
}

fn file_row(article: &Arc<Article>, file: &File) -> Element {
    let saved = Arc::clone(article);
    let saving = Saving {
        url: file.url.clone(),
        name: file.file_name(),
    };
    container(
        row! {
            icon(MaterialSymbol::DESCRIPTION).extent(Length::px(28.0)).color(brand::accent());
            column! {
                text(file.file_name()).label().semibold().no_wrap();
                text(rikka_format::format_bytes(file.size)).caption().muted();
            }
            .grow(1.0)
            .min_width(0.0);
            button(icon(MaterialSymbol::DOWNLOAD).extent(Length::px(20.0)))
                .secondary()
                .icon_only()
                .on_press(move |fanbox: &mut Fanbox| fanbox.save(Arc::clone(&saved), vec![saving.clone()]))
                .tooltip(tr!("fanbox.save.file"));
        }
        .gap(Space::NORMAL)
        .align_items(Align::Center),
    )
    .padding(Inset::all(Space::NORMAL))
    .background(palette().surface)
    .border(1.0, palette().outline)
    .radius(Corner::Panel)
    .fill_width()
    .any()
}

fn link_card(url: &str, title: Option<&str>) -> Element {
    let opened = url.to_owned();
    container(
        row! {
            icon(MaterialSymbol::LINK).extent(Length::px(20.0)).color(brand::link());
            column! {
                if let Some(title) = title {
                    text(title.to_owned()).label().semibold().no_wrap();
                }
                text(url.to_owned()).caption().muted().no_wrap();
            }
            .grow(1.0)
            .min_width(0.0);
            icon(MaterialSymbol::OPEN_IN_NEW).extent(Length::px(18.0)).color(palette().text_muted);
        }
        .gap(Space::SNUG)
        .align_items(Align::Center),
    )
    .padding(Inset::all(Space::NORMAL))
    .border(1.0, palette().outline)
    .radius(Corner::Panel)
    .on_press(move |fanbox: &mut Fanbox| fanbox.follow_url(opened.clone()))
    .fill_width()
    .any()
}

fn actions(article: &Arc<Article>) -> Element {
    let post = &article.post;
    let id = post.id.clone();
    let liked = post.liked;
    let savings = every_saving(article);
    let saved = Arc::clone(article);
    let url = Address::Post {
        creator: Some(post.creator.clone()),
        id: post.id.clone(),
    }
    .url();
    let copied = url.clone();
    let like_face = row! {
        motion::mark(
            liked,
            match liked {
                true => icon(MaterialSymbol::FAVORITE).extent(Length::px(20.0)).filled().color(brand::like()),
                false => icon(MaterialSymbol::FAVORITE).extent(Length::px(20.0)),
            },
        );
        motion::roll(post.likes, text(rikka_format::format_count(post.likes)).label().tabular());
    }
    .gap(Space::TIGHT)
    .align_items(Align::Center);
    let has_savings = !savings.is_empty();
    row! {
        button(like_face)
            .secondary()
            .enabled(!liked && !post.restricted)
            .on_press(move |fanbox: &mut Fanbox| fanbox.like(id.clone()))
            .tooltip(tr!("fanbox.post.like"));
        spacer().grow(1.0);
        if has_savings {
            button(
                row! {
                    icon(MaterialSymbol::DOWNLOAD).extent(Length::px(18.0));
                    text(tr!("fanbox.save.all", count = savings.len() as i64)).label();
                }
                .gap(Space::TIGHT)
                .align_items(Align::Center),
            )
            .ghost()
            .on_press(move |fanbox: &mut Fanbox| fanbox.save(Arc::clone(&saved), savings.clone()));
        }
        menu_button(icon(MaterialSymbol::SHARE).extent(Length::px(20.0)), move || {
            let copied = copied.clone();
            let opened = url.clone();
            vec![
                menu_item(tr!("fanbox.share.copy"))
                    .icon(MaterialSymbol::LINK)
                    .on_press(move |fanbox: &mut Fanbox| fanbox.copy_link(copied.clone())),
                menu_item(tr!("fanbox.share.browser"))
                    .icon(MaterialSymbol::OPEN_IN_NEW)
                    .on_press(move |fanbox: &mut Fanbox| fanbox.open_in_browser(opened.clone())),
            ]
        })
        .ghost()
        .icon_only()
        .indicator(false)
        .tooltip(tr!("fanbox.share.title"));
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width()
    .any()
}

fn neighbours(article: &Arc<Article>) -> Option<Element> {
    if article.previous.is_none() && article.next.is_none() {
        return None;
    }
    let creator = article.post.creator.clone();
    let link = |neighbour: &fanbox_api::Neighbour, label: Label, symbol: MaterialSymbol| {
        let route = Route::Post {
            creator: Some(creator.clone()),
            id: neighbour.id.clone(),
        };
        button(
            column! {
                row! {
                    icon(symbol).extent(Length::px(16.0)).color(brand::link());
                    text(label).caption().color(brand::link());
                }
                .gap(Space::HAIR)
                .align_items(Align::Center);
                text(neighbour.title.clone()).label().semibold().no_wrap();
            }
            .gap(Space::HAIR),
        )
        .secondary()
        .on_press(move |fanbox: &mut Fanbox| fanbox.open(route.clone()))
        .grow(1.0)
        .any()
    };
    Some(
        row! {
            article.next.as_ref().map(|next| link(next, tr!("fanbox.post.newer"), MaterialSymbol::ARROW_BACK));
            article.previous.as_ref().map(|previous| link(previous, tr!("fanbox.post.older"), MaterialSymbol::ARROW_FORWARD));
        }
        .gap(Space::SNUG)
        .fill_width()
        .any(),
    )
}

fn comments(fanbox: &Fanbox, article: &Arc<Article>) -> Element {
    let id = article.post.id.clone();
    let thread = fanbox.here().feeds.thread(&id);
    let mut rows: Vec<Element> = Vec::new();
    if let Some(thread) = thread {
        for comment in &thread.comments {
            rows.push(comment_row(&id, comment, comment, false));
            for reply in &comment.replies {
                rows.push(comment_row(&id, comment, reply, true));
            }
        }
        if thread.loading {
            rows.push(
                container(spinner())
                    .center()
                    .padding(Inset::all(Space::NORMAL))
                    .fill_width()
                    .any(),
            );
        } else if let Some(error) = &thread.error {
            rows.push(text(error.clone()).caption().danger().any());
        } else if thread.next.is_some() {
            let more = id.clone();
            rows.push(
                button(text(tr!("fanbox.comments.more")))
                    .ghost()
                    .on_press(move |fanbox: &mut Fanbox| fanbox.more_comments(more.clone()))
                    .any(),
            );
        } else if thread.comments.is_empty() {
            rows.push(text(tr!("fanbox.comments.none")).label().muted().any());
        }
    }
    column! {
        text(tr!("fanbox.comments.title", count = &rikka_format::format_count(article.post.comments))).title().bold();
        if article.commenting {
            composer(fanbox, &id);
        }
        column_of(rows).gap(Space::SNUG).fill_width();
    }
    .gap(Space::NORMAL)
    .fill_width()
    .any()
}

fn composer(fanbox: &Fanbox, post: &PostId) -> Element {
    let composer = &fanbox.here().composer;
    let replying = composer
        .replying
        .as_ref()
        .filter(|replying| &replying.post == post)
        .map(|replying| replying.name.clone());
    let sending = *composer.sending;
    let sent = post.clone();
    let submitted = post.clone();
    column! {
        collapsible(replying.map(|name| {
            row! {
                icon(MaterialSymbol::REPLY).extent(Length::px(16.0)).color(palette().text_muted);
                text(tr!("fanbox.comments.replying", name = name.as_str())).caption().muted().grow(1.0);
                button(icon(MaterialSymbol::CLOSE).extent(Length::px(16.0)))
                    .ghost()
                    .icon_only()
                    .small()
                    .on_press(Fanbox::cancel_reply)
                    .tooltip(tr!("fanbox.cancel"));
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center)
            .fill_width()
        }))
        .fill_width();
        row! {
            text_field(&composer.draft)
                .placeholder(tr!("fanbox.comments.placeholder"))
                .enabled(!sending)
                .on_submit(move |fanbox: &mut Fanbox| fanbox.send_comment(submitted.clone()))
                .grow(1.0);
            button(text(tr!("fanbox.comments.send")))
                .primary()
                .enabled(!sending)
                .on_press(move |fanbox: &mut Fanbox| fanbox.send_comment(sent.clone()));
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width();
    }
    .gap(Space::TIGHT)
    .fill_width()
    .any()
}

fn comment_row(post: &PostId, root: &Comment, comment: &Comment, reply: bool) -> Element {
    let user = comment.user.clone();
    let reply_post = post.clone();
    let root_id = root.id.clone();
    let parent = comment.id.clone();
    let name = user.name.clone();
    let deleted = comment.clone();
    let deleted_post = post.clone();
    let own = comment.own;
    row! {
        pictures::face(user.icon.as_deref(), &user.name, COMMENT_FACE);
        column! {
            row! {
                text(user.name.clone()).label().semibold().no_wrap().shrink(1.0).min_width(0.0);
                text(format::since(comment.at)).caption().muted().no_wrap();
            }
            .gap(Space::SNUG)
            .align_items(Align::Center);
            text(comment.body.clone()).label();
            row! {
                button(text(tr!("fanbox.comments.reply")).caption())
                    .ghost()
                    .small()
                    .on_press(move |fanbox: &mut Fanbox| {
                        fanbox.reply_to(reply_post.clone(), root_id.clone(), parent.clone(), name.clone())
                    });
                if own {
                    button(text(tr!("fanbox.comments.delete")).caption())
                        .ghost()
                        .small()
                        .on_press(move |fanbox: &mut Fanbox| fanbox.delete_comment(deleted_post.clone(), &deleted));
                }
            }
            .gap(Space::HAIR);
        }
        .gap(Space::HAIR)
        .grow(1.0)
        .min_width(0.0);
    }
    .gap(Space::SNUG)
    .align_items(Align::Start)
    .padding(Inset::exact(0.0, 0.0, 0.0, if reply { REPLY_INDENT } else { 0.0 }))
    .fill_width()
    .any()
}
