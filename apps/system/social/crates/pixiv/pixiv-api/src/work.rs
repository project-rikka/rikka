use crate::model::Rating;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Work {
    #[default]
    Illust,
    Manga,
    Novel,
}

impl Work {
    pub const ALL: [Work; 3] = [Work::Illust, Work::Manga, Work::Novel];

    #[must_use]
    pub fn is_novel(self) -> bool {
        self == Work::Novel
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Chart {
    Daily,
    Weekly,
    Monthly,
    Rookie,
    Original,
    Male,
    Female,
    Ai,
    DailyAdult,
    WeeklyAdult,
    MaleAdult,
    FemaleAdult,
    AiAdult,
    Grotesque,
}

const ILLUST_CHARTS: [(Chart, &str); 14] = [
    (Chart::Daily, "day"),
    (Chart::Weekly, "week"),
    (Chart::Monthly, "month"),
    (Chart::Rookie, "week_rookie"),
    (Chart::Original, "week_original"),
    (Chart::Male, "day_male"),
    (Chart::Female, "day_female"),
    (Chart::Ai, "day_ai"),
    (Chart::DailyAdult, "day_r18"),
    (Chart::WeeklyAdult, "week_r18"),
    (Chart::MaleAdult, "day_male_r18"),
    (Chart::FemaleAdult, "day_female_r18"),
    (Chart::AiAdult, "day_r18_ai"),
    (Chart::Grotesque, "week_r18g"),
];

const MANGA_CHARTS: [(Chart, &str); 7] = [
    (Chart::Daily, "day_manga"),
    (Chart::Weekly, "week_manga"),
    (Chart::Monthly, "month_manga"),
    (Chart::Rookie, "week_rookie_manga"),
    (Chart::DailyAdult, "day_r18_manga"),
    (Chart::WeeklyAdult, "week_r18_manga"),
    (Chart::Grotesque, "week_r18g_manga"),
];

const NOVEL_CHARTS: [(Chart, &str); 12] = [
    (Chart::Daily, "day"),
    (Chart::Weekly, "week"),
    (Chart::Rookie, "week_rookie"),
    (Chart::Male, "day_male"),
    (Chart::Female, "day_female"),
    (Chart::Ai, "week_ai"),
    (Chart::DailyAdult, "day_r18"),
    (Chart::WeeklyAdult, "week_r18"),
    (Chart::MaleAdult, "day_male_r18"),
    (Chart::FemaleAdult, "day_female_r18"),
    (Chart::AiAdult, "week_ai_r18"),
    (Chart::Grotesque, "week_r18g"),
];

impl Chart {
    pub fn of(work: Work) -> impl Iterator<Item = Chart> {
        table(work).iter().map(|(chart, _)| *chart)
    }

    #[must_use]
    pub fn mode(self, work: Work) -> Option<&'static str> {
        table(work)
            .iter()
            .find(|(chart, _)| *chart == self)
            .map(|(_, mode)| *mode)
    }

    #[must_use]
    pub fn from_mode(work: Work, mode: &str) -> Option<Chart> {
        table(work)
            .iter()
            .find(|(_, known)| *known == mode)
            .map(|(chart, _)| *chart)
    }

    #[must_use]
    pub fn rating(self) -> Rating {
        match self {
            Chart::DailyAdult
            | Chart::WeeklyAdult
            | Chart::MaleAdult
            | Chart::FemaleAdult
            | Chart::AiAdult => Rating::R18,
            Chart::Grotesque => Rating::R18G,
            _ => Rating::General,
        }
    }
}

fn table(work: Work) -> &'static [(Chart, &'static str)] {
    match work {
        Work::Illust => &ILLUST_CHARTS,
        Work::Manga => &MANGA_CHARTS,
        Work::Novel => &NOVEL_CHARTS,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Matching {
    #[default]
    PartialTags,
    ExactTags,
    TitleCaption,
    Text,
    Keyword,
}

impl Matching {
    #[must_use]
    pub fn of(work: Work) -> &'static [Matching] {
        match work {
            Work::Novel => &[
                Matching::PartialTags,
                Matching::ExactTags,
                Matching::Text,
                Matching::Keyword,
            ],
            Work::Illust | Work::Manga => &[
                Matching::PartialTags,
                Matching::ExactTags,
                Matching::TitleCaption,
            ],
        }
    }

    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Matching::PartialTags => "partial_match_for_tags",
            Matching::ExactTags => "exact_match_for_tags",
            Matching::TitleCaption => "title_and_caption",
            Matching::Text => "text",
            Matching::Keyword => "keyword",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Sort {
    #[default]
    Newest,
    Oldest,
    Popular,
}

impl Sort {
    pub const ALL: [Sort; 3] = [Sort::Newest, Sort::Oldest, Sort::Popular];

    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Sort::Newest => "date_desc",
            Sort::Oldest => "date_asc",
            Sort::Popular => "popular_desc",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Span {
    #[default]
    Any,
    Day,
    Week,
    Month,
}

impl Span {
    pub const ALL: [Span; 4] = [Span::Any, Span::Day, Span::Week, Span::Month];

    #[must_use]
    pub fn code(self) -> Option<&'static str> {
        match self {
            Span::Any => None,
            Span::Day => Some("within_last_day"),
            Span::Week => Some("within_last_week"),
            Span::Month => Some("within_last_month"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Search {
    pub word: String,
    pub work: Work,
    pub matching: Matching,
    pub sort: Sort,
    pub span: Span,
    pub hide_ai: bool,
}

impl Search {
    #[must_use]
    pub fn new(word: impl Into<String>, work: Work) -> Search {
        Search {
            word: word.into(),
            work,
            ..Search::default()
        }
    }
}
