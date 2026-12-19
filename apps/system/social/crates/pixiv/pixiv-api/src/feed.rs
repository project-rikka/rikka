use std::sync::Arc;

use jiff::civil::Date;
use serde_json::Value;

use crate::error::Result;
use crate::ids::{IllustId, SeriesId, UserId};
use crate::model::{Illust, IllustSeries, Novel, NovelSeries, UserPreview, Visibility};
use crate::page::{Cursor, Page};
use crate::parse;
use crate::request::Request;
use crate::work::{Chart, Search, Work};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    Recommended(Work),
    Following {
        work: Work,
        visibility: Option<Visibility>,
    },
    Ranking {
        work: Work,
        chart: Chart,
        date: Option<Date>,
    },
    Latest(Work),
    Search(Search),
    People(String),
    UserWorks {
        user: UserId,
        work: Work,
    },
    Bookmarks {
        user: UserId,
        work: Work,
        visibility: Visibility,
        tag: Option<String>,
    },
    Related(IllustId),
    IllustSeries(SeriesId),
    NovelSeries(SeriesId),
    Followed {
        user: UserId,
        visibility: Visibility,
    },
    Followers(UserId),
    RelatedUsers(UserId),
    SuggestedUsers,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    Illust(Arc<Illust>),
    Novel(Arc<Novel>),
    User(Arc<UserPreview>),
}

impl Entry {
    #[must_use]
    pub fn key(&self) -> (u8, u64) {
        match self {
            Entry::Illust(illust) => (0, illust.id.get()),
            Entry::Novel(novel) => (1, novel.id.get()),
            Entry::User(preview) => (2, preview.user.id.get()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Head {
    IllustSeries(IllustSeries),
    NovelSeries(NovelSeries),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    pub page: Page<Entry>,
    pub ranking: Vec<Entry>,
    pub head: Option<Head>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    Illusts,
    Novels,
    Users,
}

impl Source {
    #[must_use]
    pub fn request(&self, cursor: Option<&Cursor>) -> Request {
        if let Some(cursor) = cursor {
            return Request::next(cursor);
        }
        match self {
            Source::Recommended(work) => Request::recommended(*work),
            Source::Following { work, visibility } => Request::following(*work, *visibility),
            Source::Ranking { work, chart, date } => Request::ranking(*work, *chart, *date),
            Source::Latest(work) => Request::latest(*work),
            Source::Search(search) => Request::search(search),
            Source::People(word) => Request::search_users(word),
            Source::UserWorks { user, work } => Request::user_works(*user, *work),
            Source::Bookmarks {
                user,
                work,
                visibility,
                tag,
            } => Request::bookmarks(*user, *work, *visibility, tag.as_deref()),
            Source::Related(illust) => Request::related(*illust),
            Source::IllustSeries(series) => Request::illust_series(*series),
            Source::NovelSeries(series) => Request::novel_series(*series),
            Source::Followed { user, visibility } => Request::followed_users(*user, *visibility),
            Source::Followers(user) => Request::followers(*user),
            Source::RelatedUsers(user) => Request::related_users(*user),
            Source::SuggestedUsers => Request::recommended_users(),
        }
    }

    pub fn parse(&self, value: &Value, first: bool) -> Result<Listing> {
        let head = match (self, first) {
            (Source::IllustSeries(_), true) => {
                Some(Head::IllustSeries(parse::illust_series(value)?.0))
            }
            (Source::NovelSeries(_), true) => {
                Some(Head::NovelSeries(parse::novel_series(value)?.0))
            }
            _ => None,
        };
        let (page, ranking) = match self.shape() {
            Shape::Illusts => (
                entries(parse::illusts(value), |illust| {
                    Entry::Illust(Arc::new(illust))
                }),
                parse::ranking_illusts(value)
                    .into_iter()
                    .map(|illust| Entry::Illust(Arc::new(illust)))
                    .collect(),
            ),
            Shape::Novels => (
                entries(parse::novels(value), |novel| Entry::Novel(Arc::new(novel))),
                parse::ranking_novels(value)
                    .into_iter()
                    .map(|novel| Entry::Novel(Arc::new(novel)))
                    .collect(),
            ),
            Shape::Users => (
                entries(parse::user_previews(value), |preview| {
                    Entry::User(Arc::new(preview))
                }),
                Vec::new(),
            ),
        };
        Ok(Listing {
            page,
            ranking,
            head,
        })
    }

    #[must_use]
    pub fn work(&self) -> Option<Work> {
        match self {
            Source::Recommended(work)
            | Source::Following { work, .. }
            | Source::Ranking { work, .. }
            | Source::Latest(work)
            | Source::UserWorks { work, .. }
            | Source::Bookmarks { work, .. } => Some(*work),
            Source::Search(search) => Some(search.work),
            Source::Related(_) | Source::IllustSeries(_) => Some(Work::Illust),
            Source::NovelSeries(_) => Some(Work::Novel),
            Source::People(_)
            | Source::Followed { .. }
            | Source::Followers(_)
            | Source::RelatedUsers(_)
            | Source::SuggestedUsers => None,
        }
    }

    fn shape(&self) -> Shape {
        match self.work() {
            Some(Work::Novel) => Shape::Novels,
            Some(Work::Illust | Work::Manga) => Shape::Illusts,
            None => Shape::Users,
        }
    }
}

fn entries<T>(page: Page<T>, wrap: impl Fn(T) -> Entry) -> Page<Entry> {
    Page::new(page.items.into_iter().map(wrap).collect(), page.next)
}
