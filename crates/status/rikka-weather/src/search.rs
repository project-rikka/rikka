use std::sync::OnceLock;
use std::time::SystemTime;

use crate::cache::{Cache, CacheEntry};
use crate::error::{Error, Result};
use crate::fetch::{Fetcher, parsed};
use crate::nominatim;
use crate::open_meteo::geocoding;
use crate::place::Place;
use crate::schedule::SEARCH_LIFE;

const FOUND: usize = 10;
const COUNTRY_CODE_LENGTH: usize = 2;
const GEONAMES_ATTRIBUTION: &str = "Places from GeoNames by Open-Meteo.com";
const OPENSTREETMAP_ATTRIBUTION: &str = "Places © OpenStreetMap contributors";

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum Gazetteer {
    GeoNames,
    OpenStreetMap,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Found {
    pub places: Vec<Place>,
    gazetteer: Gazetteer,
}

impl Found {
    #[must_use]
    pub fn attribution(&self) -> &'static str {
        match self.gazetteer {
            Gazetteer::GeoNames => GEONAMES_ATTRIBUTION,
            Gazetteer::OpenStreetMap => OPENSTREETMAP_ATTRIBUTION,
        }
    }
}

#[derive(Clone, Debug)]
#[must_use]
pub struct Search {
    name: String,
    country: Option<String>,
}

impl Search {
    pub fn new(name: impl Into<String>) -> Search {
        Search {
            name: name.into(),
            country: None,
        }
    }

    pub fn country(mut self, code: impl Into<String>) -> Search {
        self.country = Some(code.into());
        self
    }

    pub async fn run(self) -> Result<Found> {
        let country = self.country.as_deref().map(country_code).transpose()?;
        let name = self.name.trim();
        if name.is_empty() {
            return Ok(Found {
                places: Vec::new(),
                gazetteer: Gazetteer::GeoNames,
            });
        }
        let language = rikka_i18n::current_locale().language().to_owned();
        let key = format!(
            "search-{language}-{}-{}",
            country.as_deref().unwrap_or_default(),
            name.to_lowercase()
        );
        let cache = Cache::shared();
        let now = SystemTime::now();
        let remembered = cache
            .read(&key)
            .filter(|entry| entry.younger_than(SEARCH_LIFE, now))
            .and_then(|entry| serde_json::from_str::<Found>(&entry.body).ok());
        if let Some(found) = remembered {
            return Ok(found);
        }
        let found = looked_up(searching()?, name, country.as_deref(), &language).await?;
        match serde_json::to_string(&found) {
            Ok(body) => cache.write(&key, &CacheEntry::new(now, body)),
            Err(error) => tracing::debug!("failed to remember found places: {error}"),
        }
        Ok(found)
    }
}

fn searching() -> Result<&'static Fetcher> {
    static FETCHER: OnceLock<Fetcher> = OnceLock::new();
    if let Some(fetcher) = FETCHER.get() {
        return Ok(fetcher);
    }
    let fetcher = Fetcher::new()?;
    Ok(FETCHER.get_or_init(|| fetcher))
}

async fn looked_up(
    fetcher: &Fetcher,
    name: &str,
    country: Option<&str>,
    language: &str,
) -> Result<Found> {
    let body = fetcher.geocode(name, country, language, FOUND).await?;
    let places = parsed::<geocoding::Answer>(&body)?.into_places();
    if !places.is_empty() {
        return Ok(Found {
            places,
            gazetteer: Gazetteer::GeoNames,
        });
    }
    let body = fetcher.look_up(name, country, language, FOUND).await?;
    let places = parsed::<Vec<nominatim::Answer>>(&body)?
        .into_iter()
        .filter_map(nominatim::Answer::into_found)
        .collect();
    Ok(Found {
        places,
        gazetteer: Gazetteer::OpenStreetMap,
    })
}

fn country_code(code: &str) -> Result<String> {
    match code.len() == COUNTRY_CODE_LENGTH && code.bytes().all(|byte| byte.is_ascii_alphabetic()) {
        true => Ok(code.to_ascii_uppercase()),
        false => Err(Error::InvalidCountry(code.to_owned())),
    }
}
