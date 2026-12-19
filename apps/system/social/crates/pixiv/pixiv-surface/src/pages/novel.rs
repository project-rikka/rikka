use std::sync::Arc;

use pixiv_api::{Address, Block, Inline, Novel, NovelId, NovelText, Subject};
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use super::comments;
use super::illust::{bookmark_buttons, share_menu, stat, tags};
use crate::hub::Pixiv;
use crate::nav::{Route, UserTab};
use crate::rich::rich;
use crate::tiles::{ai_chip, follow_button, hidden, rating_chip};
use crate::{brand, format, pictures};
use social_surface::Loadable;

const MOST_TEXT: f32 = 760.0;
const COVER: (f32, f32) = (140.0, 196.0);
const READING: f32 = 0.6;
const LEADING: f32 = 1.9;

pub(crate) fn view(pixiv: &Pixiv, id: NovelId) -> Element {
    let feeds = pixiv.here().feeds.seen();
    let Some(novel) = feeds.find_novel(id) else {
        let body = match feeds.novels.get(&id) {
            Some(Loadable::Failed(error)) => status_page(MaterialSymbol::ERROR, error.clone())
                .tint(palette().danger)
                .action(
                    button(text(tr!("pixiv.retry")))
                        .secondary()
                        .on_press(Pixiv::refresh_top),
                )
                .fill()
                .any(),
            _ => container(spinner()).center().fill().any(),
        };
        return super::framed(
            pixiv,
            tr!("pixiv.novel.title"),
            None,
            motion::swap("waiting", body),
        );
    };
    let width = super::content_width(pixiv).min(MOST_TEXT);
    let body = scrollable(
        container(
            column! {
                head(pixiv, &novel);
                reader(pixiv, &novel);
                comments::section(pixiv, Subject::Novel(id), novel.comments);
            }
            .gap(Space::LOOSE)
            .width(width),
        )
        .align_x(Align::Center)
        .padding(Inset::all(Space::LOOSE))
        .fill_width(),
    )
    .place(&pixiv.here().page_place)
    .shows(id)
    .fill()
    .any();
    super::framed(pixiv, novel.title.clone(), None, body)
}

fn head(pixiv: &Pixiv, novel: &Arc<Novel>) -> Element {
    let veiled = hidden(pixiv, novel.rating, (1, novel.id.get()));
    let (width, height) = COVER;
    let mut chips: Vec<Element> = Vec::new();
    chips.extend(rating_chip(novel.rating));
    chips.extend(ai_chip(novel.ai));
    let user = novel.user.clone();
    let author = user.id;
    let series = novel.series.clone().map(|series| {
        container(
            row! {
                icon(MaterialSymbol::AUTO_STORIES).extent(Length::px(18.0)).color(brand::accent());
                text(series.title.clone()).label().color(brand::accent()).no_wrap();
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center),
        )
        .on_press(move |pixiv: &mut Pixiv| pixiv.open(Route::NovelSeries(series.id)))
    });
    let mine = Some(user.id) == pixiv.me_id();
    let text_ready = pixiv.here().feeds.seen().texts.ready(&novel.id).cloned();
    let saved = Arc::clone(novel);
    let id = novel.id.get();
    let key = (1, id);
    column! {
        row! {
            container(pictures::framed(novel.cover.shown(), width, height, 8.0, veiled))
                .on_press(move |pixiv: &mut Pixiv| pixiv.reveal(key));
            column! {
                if !chips.is_empty() {
                    row_of(chips).gap(Space::TIGHT);
                }
                series;
                text(novel.title.clone()).display().bold();
                row! {
                    container(
                        row! {
                            pictures::face(user.avatar.as_deref(), &user.name, 28.0);
                            text(user.name.clone()).label().semibold().no_wrap();
                        }
                        .gap(Space::SNUG)
                        .align_items(Align::Center),
                    )
                    .on_press(move |pixiv: &mut Pixiv| pixiv.open(Route::User { user: author, tab: UserTab::Novels }));
                    if !mine {
                        follow_button(user.id, user.followed);
                    }
                }
                .gap(Space::SNUG)
                .align_items(Align::Center);
                text(tr!(
                    "pixiv.novel.length",
                    characters = &rikka_format::format_count(u64::from(novel.characters)),
                    pages = i64::from(novel.pages)
                ))
                .caption()
                .muted();
                row! {
                    stat(MaterialSymbol::VISIBILITY, novel.views, ("views", id));
                    stat(MaterialSymbol::FAVORITE, novel.bookmarks, ("bookmarks", id));
                    stat(MaterialSymbol::CHAT_BUBBLE, novel.comments, ("comments", id));
                    text(format::moment(novel.created)).caption().muted();
                }
                .gap(Space::NORMAL)
                .wrap_items();
            }
            .gap(Space::SNUG)
            .grow(1.0)
            .min_width(0.0);
        }
        .gap(Space::LOOSE)
        .align_items(Align::Start)
        .fill_width();
        row! {
            bookmark_buttons(Subject::Novel(novel.id), novel.bookmarked);
            spacer().grow(1.0);
            button(icon(MaterialSymbol::TEXT_DECREASE).extent(Length::px(20.0)))
                .ghost()
                .icon_only()
                .on_press(|pixiv: &mut Pixiv| pixiv.step_text_size(-1))
                .tooltip(tr!("pixiv.novel.smaller"));
            button(icon(MaterialSymbol::TEXT_INCREASE).extent(Length::px(20.0)))
                .ghost()
                .icon_only()
                .on_press(|pixiv: &mut Pixiv| pixiv.step_text_size(1))
                .tooltip(tr!("pixiv.novel.larger"));
            button(icon(MaterialSymbol::DOWNLOAD).extent(Length::px(20.0)))
                .ghost()
                .icon_only()
                .enabled(text_ready.is_some())
                .on_press(move |pixiv: &mut Pixiv| {
                    if let Some(text) = text_ready.clone() {
                        pixiv.save_novel(Arc::clone(&saved), text);
                    }
                })
                .tooltip(tr!("pixiv.save.text"));
            share_menu(Address::Novel(novel.id).url());
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width();
        if !novel.caption.is_empty() {
            rich(&novel.caption, 15.0, ("novel-caption", id));
        }
        tags(&novel.tags);
    }
    .gap(Space::NORMAL)
    .fill_width()
    .any()
}

fn reader(pixiv: &Pixiv, novel: &Arc<Novel>) -> Element {
    let feeds = pixiv.here().feeds.seen();
    let content = match feeds.texts.get(&novel.id) {
        Some(Loadable::Ready(text)) => Arc::clone(text),
        Some(Loadable::Failed(error)) => {
            return text(error.clone()).caption().danger().any();
        }
        _ => {
            return container(spinner())
                .center()
                .padding(Inset::all(Space::WIDE))
                .fill_width()
                .any();
        }
    };
    if hidden(pixiv, novel.rating, (1, novel.id.get())) {
        let key = (1, novel.id.get());
        return container(
            column! {
                icon(MaterialSymbol::VISIBILITY_OFF).extent(Length::px(32.0)).color(palette().text_muted);
                text(tr!("pixiv.work.reveal")).label().muted();
            }
            .gap(Space::SNUG)
            .align_items(Align::Center),
        )
        .center()
        .padding(Inset::all(Space::WIDE))
        .background(palette().surface_variant)
        .radius(Corner::Panel)
        .on_press(move |pixiv: &mut Pixiv| pixiv.reveal(key))
        .fill_width()
        .any();
    }
    let count = content.pages.len().max(1);
    let page = pixiv
        .here()
        .reading
        .get(&novel.id)
        .copied()
        .unwrap_or(0)
        .min(count - 1);
    let size = pixiv.text_size();
    let blocks: Vec<Element> = content
        .pages
        .get(page)
        .map(|shown| {
            shown
                .blocks
                .iter()
                .enumerate()
                .map(|(index, block)| block_view(novel.id, block, size, (page, index)))
                .collect()
        })
        .unwrap_or_default();
    column! {
        pager(novel.id, &content, page, count);
        motion::advance(page, column_of(blocks).gap(Space::HAIR).fill_width());
        pager(novel.id, &content, page, count);
        series_links(&content, page + 1 == count);
    }
    .gap(Space::LOOSE)
    .fill_width()
    .any()
}

fn pager(novel: NovelId, content: &NovelText, page: usize, count: usize) -> Element {
    let chapters = content.page_of_chapters();
    let chapter_menu = (!chapters.is_empty()).then(|| {
        menu_button(
            row! {
                icon(MaterialSymbol::FORMAT_LIST_BULLETED).extent(Length::px(18.0));
                text(tr!("pixiv.novel.chapters")).label();
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center),
            move || {
                chapters
                    .iter()
                    .map(|(at, title)| {
                        let at = *at;
                        menu_item(title.clone())
                            .selected(at == page)
                            .on_press(move |pixiv: &mut Pixiv| pixiv.turn_page(novel, at))
                    })
                    .collect()
            },
        )
        .ghost()
        .indicator(false)
    });
    row! {
        button(icon(MaterialSymbol::CHEVRON_LEFT).extent(Length::px(20.0)))
            .ghost()
            .icon_only()
            .enabled(page > 0)
            .on_press(move |pixiv: &mut Pixiv| pixiv.turn_page(novel, page.saturating_sub(1)))
            .tooltip(tr!("pixiv.novel.previous-page"));
        motion::roll(page, text(format!("{} / {count}", page + 1)).label().tabular());
        button(icon(MaterialSymbol::CHEVRON_RIGHT).extent(Length::px(20.0)))
            .ghost()
            .icon_only()
            .enabled(page + 1 < count)
            .on_press(move |pixiv: &mut Pixiv| pixiv.turn_page(novel, page + 1))
            .tooltip(tr!("pixiv.novel.next-page"));
        chapter_menu;
        spacer().grow(1.0);
        button(
            row! {
                icon(MaterialSymbol::BOOKMARK_ADD).extent(Length::px(18.0));
                text(tr!("pixiv.novel.mark")).label();
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center),
        )
        .ghost()
        .on_press(move |pixiv: &mut Pixiv| pixiv.set_marker(novel, page));
    }
    .gap(Space::TIGHT)
    .align_items(Align::Center)
    .fill_width()
    .any()
}

fn series_links(content: &NovelText, last: bool) -> Option<Element> {
    if !last || (content.previous.is_none() && content.next.is_none()) {
        return None;
    }
    let link = |neighbour: &pixiv_api::Neighbour, label: Label, symbol: MaterialSymbol| {
        let id = neighbour.id;
        button(
            column! {
                row! {
                    icon(symbol).extent(Length::px(16.0)).color(brand::accent());
                    text(label).caption().color(brand::accent());
                }
                .gap(Space::HAIR)
                .align_items(Align::Center);
                text(neighbour.title.clone()).label().semibold().no_wrap();
            }
            .gap(Space::HAIR),
        )
        .secondary()
        .on_press(move |pixiv: &mut Pixiv| pixiv.open(Route::Novel(id)))
        .grow(1.0)
        .any()
    };
    Some(
        row! {
            content.previous.as_ref().map(|previous| link(previous, tr!("pixiv.novel.previous-episode"), MaterialSymbol::ARROW_BACK));
            content.next.as_ref().map(|next| link(next, tr!("pixiv.novel.next-episode"), MaterialSymbol::ARROW_FORWARD));
        }
        .gap(Space::SNUG)
        .fill_width()
        .any(),
    )
}

fn block_view(novel: NovelId, block: &Block, size: f32, at: (usize, usize)) -> Element {
    match block {
        Block::Line(inlines) => line(novel, inlines, size, at),
        Block::Blank => spacer().height(size * 0.9).any(),
        Block::Chapter(title) => container(text(title.clone()).title().bold())
            .padding(Inset::xy(Space::NONE, Space::NORMAL))
            .fill_width()
            .any(),
        Block::Picture(picture) => {
            let shown = picture.url().and_then(pictures::fetched);
            let body = match shown {
                Some(bytes) => image(bytes).fit(ImageFit::Contain).fill_width().any(),
                None => container(spinner())
                    .center()
                    .height(240.0)
                    .fill_width()
                    .any(),
            };
            let opened = match picture {
                pixiv_api::Picture::Artwork { illust, .. } => Some(*illust),
                pixiv_api::Picture::Uploaded { .. } => None,
            };
            let framed = container(body)
                .padding(Inset::xy(Space::NONE, Space::SNUG))
                .fill_width();
            match opened {
                Some(illust) => framed
                    .on_press(move |pixiv: &mut Pixiv| pixiv.open(Route::Illust(illust)))
                    .any(),
                None => framed.any(),
            }
        }
        Block::Jump(page) => jump(novel, *page),
    }
}

fn jump(novel: NovelId, page: u32) -> Element {
    let target = (page as usize).saturating_sub(1);
    button(text(tr!("pixiv.novel.jump", page = i64::from(page))))
        .secondary()
        .on_press(move |pixiv: &mut Pixiv| pixiv.turn_page(novel, target))
        .any()
}

fn line(novel: NovelId, inlines: &[Inline], size: f32, at: (usize, usize)) -> Element {
    let mut content = String::new();
    let mut spans = Vec::new();
    let mut links = Vec::new();
    let mut targets: Vec<Target> = Vec::new();
    for inline in inlines {
        match inline {
            Inline::Text(text) => content.push_str(text),
            Inline::Ruby { base, reading } => {
                content.push_str(base);
                let start = content.len();
                content.push_str(&format!("\u{ff08}{reading}\u{ff09}"));
                spans.push(
                    TextSpan::new(start..content.len())
                        .font_size(size * READING)
                        .color(palette().text_muted),
                );
            }
            Inline::Link { text, url } => {
                let start = content.len();
                content.push_str(text);
                spans.push(TextSpan::new(start..content.len()).color(brand::accent()));
                links.push(start..content.len());
                targets.push(Target::Url(url.clone()));
            }
            Inline::Jump(page) => {
                let start = content.len();
                content.push_str(tr!("pixiv.novel.jump", page = i64::from(*page)).as_ref());
                spans.push(TextSpan::new(start..content.len()).color(brand::accent()));
                links.push(start..content.len());
                targets.push(Target::Page((*page as usize).saturating_sub(1)));
            }
        }
    }
    let mut run = rich_text(content)
        .spans(spans)
        .text_size(size)
        .line_height((size * LEADING).round())
        .selectable(("pixiv-novel-line", novel.get(), at));
    if !links.is_empty() {
        run = run
            .links(links)
            .on_link(
                move |pixiv: &mut Pixiv, index: usize| match targets.get(index) {
                    Some(Target::Url(url)) => pixiv.follow_url(url.clone()),
                    Some(Target::Page(page)) => pixiv.turn_page(novel, *page),
                    None => {}
                },
            );
    }
    run.fill_width().any()
}

#[derive(Clone, Debug)]
enum Target {
    Url(String),
    Page(usize),
}
