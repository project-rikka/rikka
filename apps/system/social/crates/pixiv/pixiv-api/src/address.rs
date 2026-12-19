use percent_encoding::percent_decode_str;
use url::Url;

use crate::ids::{IllustId, NovelId, SeriesId, UserId};
use crate::work::{Chart, Work};

const WEB: &str = "https://www.pixiv.net";
const HOSTS: [&str; 3] = ["www.pixiv.net", "pixiv.net", "touch.pixiv.net"];
const APP_SCHEME: &str = "pixiv";
const LANGUAGES: [&str; 3] = ["en", "ja", "zh"];

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Address {
    Home(Work),
    Illust(IllustId),
    Novel(NovelId),
    IllustSeries { user: UserId, series: SeriesId },
    NovelSeries(SeriesId),
    User(UserId),
    UserWorks { user: UserId, work: Work },
    UserBookmarks { user: UserId, work: Work },
    Following(Work),
    Ranking { work: Work, chart: Chart },
    Search { word: String, work: Work },
    Notifications,
}

impl Address {
    #[must_use]
    pub fn parse(text: &str) -> Option<Address> {
        let url = Url::parse(text.trim()).ok()?;
        match url.scheme() {
            APP_SCHEME => app_link(&url),
            "http" | "https" => {
                let host = url.host_str()?;
                HOSTS.contains(&host).then(|| web_link(&url)).flatten()
            }
            _ => None,
        }
    }

    #[must_use]
    pub fn url(&self) -> String {
        match self {
            Address::Home(Work::Illust) => format!("{WEB}/illustration"),
            Address::Home(Work::Manga) => format!("{WEB}/manga"),
            Address::Home(Work::Novel) => format!("{WEB}/novel/"),
            Address::Illust(id) => format!("{WEB}/artworks/{id}"),
            Address::Novel(id) => format!("{WEB}/novel/show.php?id={id}"),
            Address::IllustSeries { user, series } => format!("{WEB}/user/{user}/series/{series}"),
            Address::NovelSeries(series) => format!("{WEB}/novel/series/{series}"),
            Address::User(user) => format!("{WEB}/users/{user}"),
            Address::UserWorks { user, work } => {
                format!("{WEB}/users/{user}/{}", works_segment(*work))
            }
            Address::UserBookmarks { user, work } => match work {
                Work::Novel => format!("{WEB}/users/{user}/bookmarks/novels"),
                Work::Illust | Work::Manga => format!("{WEB}/users/{user}/bookmarks/artworks"),
            },
            Address::Following(Work::Novel) => format!("{WEB}/novel/bookmark_new.php"),
            Address::Following(_) => format!("{WEB}/bookmark_new_illust.php"),
            Address::Ranking { work, chart } => {
                let mode = chart.mode(*work).unwrap_or("day");
                match work {
                    Work::Novel => format!("{WEB}/novel/ranking.php?mode={mode}"),
                    Work::Illust => {
                        format!("{WEB}/ranking.php?mode={}&content=illust", web_mode(mode))
                    }
                    Work::Manga => format!(
                        "{WEB}/ranking.php?mode={}&content=manga",
                        web_mode(mode.trim_end_matches("_manga"))
                    ),
                }
            }
            Address::Search { word, work } => {
                let segment = match work {
                    Work::Illust => "artworks",
                    Work::Manga => "manga",
                    Work::Novel => "novels",
                };
                let mut url = Url::parse(WEB).expect("the pixiv address is valid");
                url.path_segments_mut()
                    .expect("the pixiv address has a path")
                    .extend(["tags", word.as_str(), segment]);
                url.to_string()
            }
            Address::Notifications => format!("{WEB}/notify_all.php"),
        }
    }
}

fn works_segment(work: Work) -> &'static str {
    match work {
        Work::Illust => "illustrations",
        Work::Manga => "manga",
        Work::Novel => "novels",
    }
}

fn web_mode(mode: &str) -> &str {
    match mode {
        "day" => "daily",
        "week" => "weekly",
        "month" => "monthly",
        "week_rookie" => "rookie",
        "week_original" => "original",
        "day_male" => "male",
        "day_female" => "female",
        "day_ai" => "daily_ai",
        "day_r18" => "daily_r18",
        "week_r18" => "weekly_r18",
        "day_male_r18" => "male_r18",
        "day_female_r18" => "female_r18",
        "day_r18_ai" => "daily_r18_ai",
        "week_r18g" => "r18g",
        other => other,
    }
}

fn app_mode(mode: &str) -> &str {
    match mode {
        "daily" => "day",
        "weekly" => "week",
        "monthly" => "month",
        "rookie" => "week_rookie",
        "original" => "week_original",
        "male" => "day_male",
        "female" => "day_female",
        "daily_ai" => "day_ai",
        "daily_r18" => "day_r18",
        "weekly_r18" => "week_r18",
        "male_r18" => "day_male_r18",
        "female_r18" => "day_female_r18",
        "daily_r18_ai" => "day_r18_ai",
        "r18g" => "week_r18g",
        other => other,
    }
}

fn app_link(url: &Url) -> Option<Address> {
    let kind = url.host_str()?;
    let id = url.path_segments()?.find(|part| !part.is_empty())?;
    Some(match kind {
        "illusts" => Address::Illust(id.parse().ok()?),
        "novels" => Address::Novel(id.parse().ok()?),
        "users" => Address::User(id.parse().ok()?),
        _ => return None,
    })
}

fn query<'a>(url: &'a Url, name: &str) -> Option<std::borrow::Cow<'a, str>> {
    url.query_pairs()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value)
}

fn web_link(url: &Url) -> Option<Address> {
    let mut parts: Vec<String> = url
        .path_segments()?
        .filter(|part| !part.is_empty())
        .map(|part| percent_decode_str(part).decode_utf8_lossy().into_owned())
        .collect();
    if parts
        .first()
        .is_some_and(|first| LANGUAGES.contains(&first.as_str()))
    {
        parts.remove(0);
    }
    let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
    Some(match parts.as_slice() {
        [] => Address::Home(Work::Illust),
        ["illustration"] => Address::Home(Work::Illust),
        ["manga"] => Address::Home(Work::Manga),
        ["novel"] => Address::Home(Work::Novel),
        ["artworks", id] | ["i", id] => Address::Illust(id.parse().ok()?),
        ["member_illust.php"] => Address::Illust(query(url, "illust_id")?.parse().ok()?),
        ["novel", "show.php"] => Address::Novel(query(url, "id")?.parse().ok()?),
        ["novel", "series", id] => Address::NovelSeries(id.parse().ok()?),
        ["user", user, "series", series] => Address::IllustSeries {
            user: user.parse().ok()?,
            series: series.parse().ok()?,
        },
        ["users", id] | ["u", id] => Address::User(id.parse().ok()?),
        ["member.php"] => Address::User(query(url, "id")?.parse().ok()?),
        ["users", id, "illustrations"] | ["users", id, "artworks"] => Address::UserWorks {
            user: id.parse().ok()?,
            work: Work::Illust,
        },
        ["users", id, "manga"] => Address::UserWorks {
            user: id.parse().ok()?,
            work: Work::Manga,
        },
        ["users", id, "novels"] => Address::UserWorks {
            user: id.parse().ok()?,
            work: Work::Novel,
        },
        ["users", id, "bookmarks", kind, ..] => Address::UserBookmarks {
            user: id.parse().ok()?,
            work: match *kind {
                "novels" => Work::Novel,
                _ => Work::Illust,
            },
        },
        ["bookmark_new_illust.php"] => Address::Following(Work::Illust),
        ["novel", "bookmark_new.php"] => Address::Following(Work::Novel),
        ["ranking.php"] => {
            let work = match query(url, "content").as_deref() {
                Some("manga") => Work::Manga,
                _ => Work::Illust,
            };
            let mode =
                query(url, "mode").map_or_else(|| "daily".to_owned(), |mode| mode.into_owned());
            let mode = match work {
                Work::Manga => format!("{}_manga", app_mode(&mode)),
                _ => app_mode(&mode).to_owned(),
            };
            Address::Ranking {
                work,
                chart: Chart::from_mode(work, &mode).unwrap_or(Chart::Daily),
            }
        }
        ["novel", "ranking.php"] => {
            let mode =
                query(url, "mode").map_or_else(|| "day".to_owned(), |mode| mode.into_owned());
            Address::Ranking {
                work: Work::Novel,
                chart: Chart::from_mode(Work::Novel, &mode).unwrap_or(Chart::Daily),
            }
        }
        ["tags", word, rest @ ..] => Address::Search {
            word: (*word).to_owned(),
            work: match rest.first().copied() {
                Some("manga") => Work::Manga,
                Some("novels") => Work::Novel,
                _ => Work::Illust,
            },
        },
        ["search"] | ["search.php"] => Address::Search {
            word: query(url, "q").or_else(|| query(url, "word"))?.into_owned(),
            work: Work::Illust,
        },
        ["notify_all.php"] => Address::Notifications,
        _ => return None,
    })
}
