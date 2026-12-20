mod countries;
mod view;

use rikka_app::prelude::*;
use rikka_weather::{Error, Found, Place, Search};

use countries::Countries;
pub(crate) use view::{described, spot_key, view};

pub(crate) trait PlacePicking: 'static {
    fn place_search(&self) -> &PlaceSearch;

    fn place_search_mut(&mut self) -> &mut PlaceSearch;

    fn holds(&self, place: &Place) -> bool;

    fn pick(&mut self, place: Place);
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Wording {
    pub(crate) pick: &'static str,
    pub(crate) held: &'static str,
}

#[derive(Debug)]
pub(crate) enum Finding {
    Idle,
    Searching,
    Found(Found),
    Failed(Error),
}

impl Finding {
    fn stage(&self) -> &'static str {
        match self {
            Finding::Idle => "idle",
            Finding::Searching => "searching",
            Finding::Found(found) if found.places.is_empty() => "nothing",
            Finding::Found(_) => "found",
            Finding::Failed(_) => "failed",
        }
    }
}

pub(crate) struct PlaceSearch {
    key: &'static str,
    wording: Wording,
    query: TextDocument,
    country: Option<String>,
    countries: Countries,
    finding: Finding,
}

impl PlaceSearch {
    pub(crate) fn new(key: &'static str, wording: Wording) -> Self {
        Self {
            key,
            wording,
            query: TextDocument::new(""),
            country: None,
            countries: Countries::default(),
            finding: Finding::Idle,
        }
    }

    pub(crate) fn opened<P: PlacePicking>(&self) {
        if self.countries.listed().is_empty() {
            spawn_blocking(Countries::load, |page: &mut P, countries| {
                page.place_search_mut().countries = countries;
            });
        }
    }

    pub(crate) fn closed(&mut self) {
        cancel(self.key);
        if matches!(self.finding, Finding::Searching) {
            self.finding = Finding::Idle;
        }
    }

    pub(crate) fn clear(&mut self) {
        cancel(self.key);
        self.query.set_text("");
        self.finding = Finding::Idle;
    }

    fn pick_country(&mut self, at: Option<usize>) {
        self.country = at
            .and_then(|at| self.countries.listed().get(at))
            .map(|country| country.code.clone());
    }

    fn search<P: PlacePicking>(&mut self) {
        let name = self.query.text().trim().to_owned();
        motion::reshape();
        if name.is_empty() {
            cancel(self.key);
            self.finding = Finding::Idle;
            return;
        }
        let search = match &self.country {
            Some(code) => Search::new(name).country(code.clone()),
            None => Search::new(name),
        };
        self.finding = Finding::Searching;
        spawn_keyed(
            self.key,
            search.run(),
            |page: &mut P, found: Result<Found, Error>| page.place_search_mut().found(found),
        );
    }

    fn found(&mut self, found: Result<Found, Error>) {
        motion::reshape();
        self.finding = match found {
            Ok(found) => Finding::Found(found),
            Err(error) => Finding::Failed(error),
        };
    }
}

impl std::fmt::Debug for PlaceSearch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlaceSearch")
            .field("country", &self.country)
            .field("finding", &self.finding.stage())
            .finish_non_exhaustive()
    }
}
