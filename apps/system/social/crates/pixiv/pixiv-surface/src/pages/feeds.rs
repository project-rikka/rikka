use jiff::civil::Date;
use jiff::{ToSpan, ZonedDateTime};
use pixiv_api::{Chart, Head, Matching, Rating, Search, Sort, Source, Span, Visibility, Work};
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use super::grid::{self, Options};
use super::{framed, work_label, works_switch};
use crate::hub::Pixiv;
use crate::nav::Route;
use crate::rich::rich;

const ARTWORKS: [Work; 2] = [Work::Illust, Work::Novel];
const SUGGESTED: usize = 8;

pub(crate) fn view(pixiv: &Pixiv, route: &Route) -> Element {
    let Some(me) = pixiv.me_id() else {
        return spacer().any();
    };
    let Some(source) = route.source(me) else {
        return spacer().any();
    };
    let ranked = matches!(route, Route::Ranking { .. });
    let (title, strip): (Label, Option<Element>) = match route {
        Route::Home(work) => (
            tr!("pixiv.nav.home"),
            Some(works_switch(&Work::ALL, *work, Route::Home)),
        ),
        Route::Following { work, visibility } => (
            tr!("pixiv.nav.following"),
            Some(following_strip(*work, *visibility)),
        ),
        Route::Ranking { work, chart, date } => (
            tr!("pixiv.nav.ranking"),
            Some(ranking_strip(pixiv.allowed(), *work, *chart, *date)),
        ),
        Route::Bookmarks {
            work,
            visibility,
            tag,
        } => (
            tr!("pixiv.nav.bookmarks"),
            Some(bookmarks_strip(pixiv, *work, *visibility, tag.as_deref())),
        ),
        Route::Search(search) => (
            Label::from(search.word.clone()),
            Some(search_strip(
                pixiv,
                Some(search),
                false,
                pixiv.me().is_some_and(|me| me.premium),
            )),
        ),
        Route::People(word) => (
            Label::from(word.clone()),
            Some(search_strip(pixiv, None, true, false)),
        ),
        Route::IllustSeries { .. } | Route::NovelSeries(_) => (tr!("pixiv.series.title"), None),
        _ => return spacer().any(),
    };
    let head = series_head(pixiv, &source);
    let empty = match route {
        Route::Following { .. } => tr!("pixiv.feed.following-empty"),
        Route::Bookmarks { .. } => tr!("pixiv.feed.bookmarks-empty"),
        _ => tr!("pixiv.feed.empty"),
    };
    let body = grid::feed(pixiv, &source, head, Options { ranked, empty });
    framed(pixiv, title, strip, body)
}

fn series_head(pixiv: &Pixiv, source: &Source) -> Option<Element> {
    let feed = pixiv.here().feeds.feed(source)?;
    let (title, caption, count) = match feed.head.as_ref()? {
        Head::IllustSeries(series) => (series.title.clone(), series.caption.clone(), series.count),
        Head::NovelSeries(series) => (series.title.clone(), series.caption.clone(), series.count),
    };
    Some(
        column! {
            text(title).display().bold();
            text(tr!("pixiv.series.count", count = i64::from(count))).label().muted();
            if !caption.is_empty() {
                rich(&caption, 15.0, ("series", source.clone()));
            }
        }
        .gap(Space::SNUG)
        .padding(Inset::xy(Space::NONE, Space::SNUG))
        .fill_width()
        .any(),
    )
}

fn choice_menu(label: Label, items: Vec<MenuItem>) -> Element {
    menu_button(
        row! {
            text(label).label().no_wrap();
            icon(MaterialSymbol::EXPAND_MORE).extent(Length::px(18.0));
        }
        .gap(Space::HAIR)
        .align_items(Align::Center),
        move || items.clone(),
    )
    .secondary()
    .small()
    .indicator(false)
    .any()
}

fn visibility_label(visibility: Option<Visibility>) -> Label {
    match visibility {
        None => tr!("pixiv.visibility.all"),
        Some(Visibility::Public) => tr!("pixiv.visibility.public"),
        Some(Visibility::Private) => tr!("pixiv.visibility.private"),
    }
}

fn following_strip(work: Work, visibility: Option<Visibility>) -> Element {
    let work = if work == Work::Novel {
        Work::Novel
    } else {
        Work::Illust
    };
    let items = [None, Some(Visibility::Public), Some(Visibility::Private)]
        .into_iter()
        .map(|choice| {
            menu_item(visibility_label(choice))
                .selected(choice == visibility)
                .on_press(move |pixiv: &mut Pixiv| {
                    pixiv.retab(Route::Following {
                        work,
                        visibility: choice,
                    })
                })
        })
        .collect();
    row! {
        works_switch(&ARTWORKS, work, move |work| Route::Following { work, visibility });
        spacer().grow(1.0);
        choice_menu(visibility_label(visibility), items);
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width()
    .any()
}

pub(crate) fn chart_label(chart: Chart) -> Label {
    match chart {
        Chart::Daily => tr!("pixiv.chart.daily"),
        Chart::Weekly => tr!("pixiv.chart.weekly"),
        Chart::Monthly => tr!("pixiv.chart.monthly"),
        Chart::Rookie => tr!("pixiv.chart.rookie"),
        Chart::Original => tr!("pixiv.chart.original"),
        Chart::Male => tr!("pixiv.chart.male"),
        Chart::Female => tr!("pixiv.chart.female"),
        Chart::Ai => tr!("pixiv.chart.ai"),
        Chart::DailyAdult => tr!("pixiv.chart.daily-adult"),
        Chart::WeeklyAdult => tr!("pixiv.chart.weekly-adult"),
        Chart::MaleAdult => tr!("pixiv.chart.male-adult"),
        Chart::FemaleAdult => tr!("pixiv.chart.female-adult"),
        Chart::AiAdult => tr!("pixiv.chart.ai-adult"),
        Chart::Grotesque => tr!("pixiv.chart.grotesque"),
    }
}

fn yesterday() -> Date {
    ZonedDateTime::now()
        .date()
        .checked_sub(1.day())
        .unwrap_or(Date::MIN)
}

fn ranking_strip(allowed: Rating, work: Work, chart: Chart, date: Option<Date>) -> Element {
    let charts: Vec<Element> = Chart::of(work)
        .filter(|chart| chart.rating() <= allowed)
        .map(|choice| {
            let face = button(text(chart_label(choice)).label().no_wrap()).small();
            let face = match choice == chart {
                true => face.primary(),
                false => face.secondary(),
            };
            face.on_press(move |pixiv: &mut Pixiv| {
                pixiv.retab(Route::Ranking {
                    work,
                    chart: choice,
                    date,
                })
            })
            .any()
        })
        .collect();
    let shown = date.unwrap_or_else(yesterday);
    let day = |by: i64| {
        let moved = shown.checked_add(by.days()).ok();
        move |pixiv: &mut Pixiv| {
            let date = moved.filter(|moved| *moved < yesterday());
            pixiv.retab(Route::Ranking { work, chart, date });
        }
    };
    let latest = date.is_none();
    column! {
        row! {
            works_switch(&Work::ALL, work, move |work| Route::Ranking {
                work,
                chart: if chart.mode(work).is_some() { chart } else { Chart::Daily },
                date,
            });
            spacer().grow(1.0);
            button(icon(MaterialSymbol::CHEVRON_LEFT).extent(Length::px(20.0)))
                .ghost()
                .icon_only()
                .on_press(day(-1))
                .tooltip(tr!("pixiv.ranking.earlier"));
            motion::roll(shown, text(shown.strftime("%Y-%m-%d").to_string()).label().tabular());
            button(icon(MaterialSymbol::CHEVRON_RIGHT).extent(Length::px(20.0)))
                .ghost()
                .icon_only()
                .enabled(!latest)
                .on_press(day(1))
                .tooltip(tr!("pixiv.ranking.later"));
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .fill_width();
        row_of(charts).gap(Space::TIGHT).wrap_items().fill_width();
    }
    .gap(Space::SNUG)
    .fill_width()
    .any()
}

fn bookmarks_strip(
    pixiv: &Pixiv,
    work: Work,
    visibility: Visibility,
    tag: Option<&str>,
) -> Element {
    let work = if work == Work::Novel {
        Work::Novel
    } else {
        Work::Illust
    };
    let chosen = tag.map(str::to_owned);
    let tags = pixiv
        .here()
        .feeds
        .seen()
        .bookmark_tags
        .ready(&(work, visibility))
        .cloned();
    let mut items = vec![
        menu_item(tr!("pixiv.bookmarks.all-tags"))
            .selected(chosen.is_none())
            .on_press(move |pixiv: &mut Pixiv| {
                pixiv.retab(Route::Bookmarks {
                    work,
                    visibility,
                    tag: None,
                })
            }),
    ];
    if let Some(tags) = tags {
        items.extend(tags.iter().map(|tag| {
            let name = tag.name.clone();
            menu_item(format!("{} ({})", tag.name, tag.count))
                .selected(chosen.as_deref() == Some(tag.name.as_str()))
                .on_press(move |pixiv: &mut Pixiv| {
                    pixiv.retab(Route::Bookmarks {
                        work,
                        visibility,
                        tag: Some(name.clone()),
                    })
                })
        }));
    }
    let picked = Visibility::ALL
        .iter()
        .position(|known| *known == visibility)
        .unwrap_or(0);
    let tag_label = chosen
        .clone()
        .map_or_else(|| tr!("pixiv.bookmarks.all-tags"), Label::from);
    let kept = chosen.clone();
    row! {
        works_switch(&ARTWORKS, work, move |work| Route::Bookmarks {
            work,
            visibility,
            tag: None,
        });
        segmented(picked)
            .segments([tr!("pixiv.visibility.public"), tr!("pixiv.visibility.private")])
            .on_select(move |pixiv: &mut Pixiv, index: usize| {
                pixiv.retab(Route::Bookmarks {
                    work,
                    visibility: Visibility::ALL.get(index).copied().unwrap_or_default(),
                    tag: kept.clone(),
                })
            });
        spacer().grow(1.0);
        choice_menu(tag_label, items);
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .wrap_items()
    .fill_width()
    .any()
}

pub(crate) fn search_box(pixiv: &Pixiv) -> Element {
    let search = &pixiv.here().search;
    let suggestions = search.suggestions.as_ref().map(|tags| {
        let rows: Vec<Element> = tags
            .iter()
            .take(SUGGESTED)
            .map(|tag| {
                let word = tag.name.clone();
                container(
                    row! {
                        icon(MaterialSymbol::SELL).extent(Length::px(18.0)).color(palette().text_muted);
                        text(tag.name.clone()).label().no_wrap();
                        if let Some(translated) = &tag.translated {
                            text(translated.clone()).caption().muted().no_wrap();
                        }
                    }
                    .gap(Space::SNUG)
                    .align_items(Align::Center),
                )
                .padding(Inset::xy(Space::NORMAL, Space::SNUG))
                .on_press(move |pixiv: &mut Pixiv| pixiv.open_search(word.clone()))
                .fill_width()
                .any()
            })
            .collect();
        container(column_of(rows).fill_width())
            .background(palette().surface)
            .border(1.0, palette().outline)
            .radius(Corner::Panel)
            .fill_width()
    });
    column! {
        search_field(&search.draft)
            .placeholder(tr!("pixiv.search.placeholder"))
            .on_change(Pixiv::typed_search)
            .on_submit(Pixiv::submit_search)
            .fill_width();
        collapsible(suggestions).fill_width();
    }
    .gap(Space::TIGHT)
    .fill_width()
    .any()
}

fn matching_label(matching: Matching) -> Label {
    match matching {
        Matching::PartialTags => tr!("pixiv.search.partial-tags"),
        Matching::ExactTags => tr!("pixiv.search.exact-tags"),
        Matching::TitleCaption => tr!("pixiv.search.title-caption"),
        Matching::Text => tr!("pixiv.search.text"),
        Matching::Keyword => tr!("pixiv.search.keyword"),
    }
}

fn sort_label(sort: Sort) -> Label {
    match sort {
        Sort::Newest => tr!("pixiv.search.newest"),
        Sort::Oldest => tr!("pixiv.search.oldest"),
        Sort::Popular => tr!("pixiv.search.popular"),
    }
}

fn span_label(span: Span) -> Label {
    match span {
        Span::Any => tr!("pixiv.search.any-time"),
        Span::Day => tr!("pixiv.search.day"),
        Span::Week => tr!("pixiv.search.week"),
        Span::Month => tr!("pixiv.search.month"),
    }
}

fn search_strip(pixiv: &Pixiv, search: Option<&Search>, people: bool, premium: bool) -> Element {
    let word = search.map_or_else(
        || match pixiv.here().nav.top() {
            Route::People(word) => word.clone(),
            _ => String::new(),
        },
        |search| search.word.clone(),
    );
    let tab = match (people, search.map(|search| search.work)) {
        (true, _) => 2,
        (false, Some(Work::Novel)) => 1,
        _ => 0,
    };
    let picked_word = word.clone();
    let tabs = segmented(tab)
        .segments([
            work_label(Work::Illust),
            work_label(Work::Novel),
            tr!("pixiv.search.users"),
        ])
        .on_select(move |pixiv: &mut Pixiv, index: usize| {
            let route = match index {
                1 => Route::Search(Search::new(picked_word.clone(), Work::Novel)),
                2 => Route::People(picked_word.clone()),
                _ => Route::Search(Search::new(picked_word.clone(), Work::Illust)),
            };
            pixiv.retab(route);
        });
    let options = search.map(|search| {
        let choose = |change: fn(&mut Search)| {
            let mut changed = search.clone();
            change(&mut changed);
            move |pixiv: &mut Pixiv| pixiv.retab(Route::Search(changed.clone()))
        };
        let matching: Vec<MenuItem> = Matching::of(search.work)
            .iter()
            .map(|matching| {
                let mut changed = search.clone();
                changed.matching = *matching;
                menu_item(matching_label(*matching))
                    .selected(*matching == search.matching)
                    .on_press(move |pixiv: &mut Pixiv| pixiv.retab(Route::Search(changed.clone())))
            })
            .collect();
        let sorts: Vec<MenuItem> = Sort::ALL
            .iter()
            .map(|sort| {
                let mut changed = search.clone();
                changed.sort = *sort;
                menu_item(sort_label(*sort))
                    .selected(*sort == search.sort)
                    .enabled(premium || *sort != Sort::Popular)
                    .on_press(move |pixiv: &mut Pixiv| pixiv.retab(Route::Search(changed.clone())))
            })
            .collect();
        let spans: Vec<MenuItem> = Span::ALL
            .iter()
            .map(|span| {
                let mut changed = search.clone();
                changed.span = *span;
                menu_item(span_label(*span))
                    .selected(*span == search.span)
                    .on_press(move |pixiv: &mut Pixiv| pixiv.retab(Route::Search(changed.clone())))
            })
            .collect();
        let hide_ai = search.hide_ai;
        row! {
            choice_menu(matching_label(search.matching), matching);
            choice_menu(sort_label(search.sort), sorts);
            choice_menu(span_label(search.span), spans);
            spacer().grow(1.0);
            text(tr!("pixiv.search.hide-ai")).label().no_wrap();
            switch(hide_ai).on_toggle({
                let toggled = choose(|search| search.hide_ai = !search.hide_ai);
                move |pixiv: &mut Pixiv, _: bool| toggled(pixiv)
            });
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .wrap_items()
        .fill_width()
    });
    column! {
        search_box(pixiv);
        tabs;
        options;
    }
    .gap(Space::SNUG)
    .fill_width()
    .any()
}
