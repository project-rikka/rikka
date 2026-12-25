#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Freshness {
    Day,
    Week,
    Month,
    Year,
}

impl Freshness {
    pub const ALL: [Freshness; 4] = [
        Freshness::Day,
        Freshness::Week,
        Freshness::Month,
        Freshness::Year,
    ];

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Freshness::Day => "day",
            Freshness::Week => "week",
            Freshness::Month => "month",
            Freshness::Year => "year",
        }
    }

    #[must_use]
    pub fn from_name(name: &str) -> Option<Freshness> {
        Freshness::ALL
            .into_iter()
            .find(|freshness| freshness.name() == name)
    }

    pub(super) fn code(self) -> &'static str {
        match self {
            Freshness::Day => "pd",
            Freshness::Week => "pw",
            Freshness::Month => "pm",
            Freshness::Year => "py",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Query {
    pub(super) words: String,
    pub(super) freshness: Option<Freshness>,
}

impl Query {
    #[must_use]
    pub fn new(words: &str) -> Query {
        Query {
            words: words.split_whitespace().collect::<Vec<_>>().join(" "),
            freshness: None,
        }
    }

    #[must_use]
    pub fn within(mut self, freshness: Option<Freshness>) -> Query {
        self.freshness = freshness;
        self
    }
}
