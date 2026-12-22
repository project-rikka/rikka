use rikka_region_names::RegionNames;
use rikka_types::LocaleCategory;

use rikka_tzdata::{Country, Tzdata};

const HOME_CATEGORIES: [LocaleCategory; 3] = [
    LocaleCategory::Measurement,
    LocaleCategory::Time,
    LocaleCategory::Messages,
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Countries {
    listed: Vec<Country>,
    leading: usize,
}

impl Countries {
    pub(crate) fn load() -> Countries {
        let Some(tzdata) = Tzdata::find() else {
            return Countries::default();
        };
        let tag = rikka_i18n::current_locale().to_string();
        let names = RegionNames::new(&tag)
            .inspect_err(|error| tracing::warn!("country names stay in English: {error}"))
            .ok();
        let mut listed: Vec<Country> = tzdata
            .countries()
            .into_iter()
            .map(|Country { code, name }| Country {
                name: names
                    .as_ref()
                    .and_then(|names| names.of(&code))
                    .map_or(name, str::to_owned),
                code,
            })
            .collect();
        listed.sort_by(|left, right| left.name.cmp(&right.name));
        let home = home().and_then(|home| listed.iter().position(|country| country.code == home));
        let leading = match home {
            Some(at) => {
                let country = listed.remove(at);
                listed.insert(0, country);
                1
            }
            None => 0,
        };
        Countries { listed, leading }
    }

    pub(crate) fn listed(&self) -> &[Country] {
        &self.listed
    }

    pub(crate) fn leading(&self) -> usize {
        self.leading
    }

    pub(crate) fn position(&self, code: &str) -> Option<usize> {
        self.listed.iter().position(|country| country.code == code)
    }
}

fn home() -> Option<String> {
    HOME_CATEGORIES
        .iter()
        .find_map(|category| category.locale()?.territory().map(str::to_ascii_uppercase))
}
