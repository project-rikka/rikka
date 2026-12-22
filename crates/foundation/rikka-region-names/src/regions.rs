use icu_experimental::displaynames::DisplayNamesOptions;
use icu_experimental::displaynames::multi::RegionDisplayNames;
use icu_locale_core::Locale;
use icu_locale_core::subtags::Region;

use crate::error::Error;

/// Names of countries and regions in one locale, as in "Japan" or "日本" for `JP`.
pub struct RegionNames {
    names: RegionDisplayNames,
}

impl RegionNames {
    pub fn new(tag: &str) -> Result<Self, Error> {
        let locale = Locale::try_from_str(tag).map_err(|_| Error::InvalidLocale(tag.to_owned()))?;
        let names = RegionDisplayNames::try_new((&locale).into(), DisplayNamesOptions::default())
            .map_err(|error| Error::Data {
            locale: tag.to_owned(),
            reason: error.to_string(),
        })?;
        Ok(Self { names })
    }

    /// The name of an ISO 3166 region code, or `None` for a code the locale data does not name.
    pub fn of(&self, code: &str) -> Option<&str> {
        let region = Region::try_from_str(&code.to_ascii_uppercase()).ok()?;
        self.names.of(region)
    }
}

impl std::fmt::Debug for RegionNames {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RegionNames").finish_non_exhaustive()
    }
}
