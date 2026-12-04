use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

use rikka_i18n_catalog::{Args, Catalog, Error, Locale, Message};

use crate::builder::I18nBuilder;
use crate::shelf::Shelf;

#[derive(Clone, Debug)]
pub struct I18n {
    catalogs: Arc<BTreeMap<Locale, Shelf>>,
    fallbacks: Arc<[Locale]>,
    locale: Locale,
    chain: Vec<Locale>,
}

impl I18n {
    pub fn builder() -> I18nBuilder {
        I18nBuilder::default()
    }

    pub fn empty() -> Self {
        Self::shelved(BTreeMap::new(), Vec::new(), Locale::und()).0
    }

    pub(crate) fn shelved(
        catalogs: BTreeMap<Locale, Shelf>,
        fallbacks: Vec<Locale>,
        locale: Locale,
    ) -> (Self, Vec<Error>) {
        Self::from_parts(Arc::new(catalogs), fallbacks.into(), locale)
    }

    fn from_parts(
        catalogs: Arc<BTreeMap<Locale, Shelf>>,
        fallbacks: Arc<[Locale]>,
        locale: Locale,
    ) -> (Self, Vec<Error>) {
        let mut errors = Vec::new();
        let chain = resolve_chain(&catalogs, &fallbacks, &locale, &mut errors);
        let i18n = Self {
            catalogs,
            fallbacks,
            locale,
            chain,
        };
        (i18n, errors)
    }

    pub fn install(self) {
        crate::install(self);
    }

    pub fn locale(&self) -> &Locale {
        &self.locale
    }

    pub fn with_locale(&self, locale: Locale) -> Self {
        let (i18n, errors) = Self::from_parts(
            Arc::clone(&self.catalogs),
            Arc::clone(&self.fallbacks),
            locale,
        );
        for error in errors {
            tracing::warn!(%error, "skipping an unloadable catalog");
        }
        i18n
    }

    pub fn chain(&self) -> &[Locale] {
        &self.chain
    }

    pub fn catalogs(&self) -> impl Iterator<Item = &Catalog> {
        self.catalogs.values().filter_map(|shelf| {
            shelf
                .open()
                .inspect_err(|error| tracing::warn!(%error, "skipping an unloadable catalog"))
                .ok()
        })
    }

    pub fn negotiate<'a>(&self, requested: impl IntoIterator<Item = &'a Locale>) -> Option<Locale> {
        let available: Vec<Locale> = self.catalogs.keys().cloned().collect();
        rikka_i18n_catalog::negotiate(requested, &available)
    }

    pub fn message(&self, key: &str) -> Option<&Message> {
        self.lookup(key).map(|(_, message)| message)
    }

    fn lookup(&self, key: &str) -> Option<(&Locale, &Message)> {
        self.chain
            .iter()
            .find_map(|locale| Some((locale, self.catalogs.get(locale)?.opened()?.get(key)?)))
    }

    pub fn contains(&self, key: &str) -> bool {
        self.message(key).is_some()
    }

    pub fn translate(&self, key: &str) -> Option<Arc<str>> {
        self.translate_with(key, Args::EMPTY)
    }

    pub fn translate_with(&self, key: &str, args: &Args<'_>) -> Option<Arc<str>> {
        let (locale, message) = self.lookup(key)?;
        Some(match message.as_literal() {
            Some(literal) => literal.clone(),
            None => message.format(locale.language(), args),
        })
    }

    pub fn tr(&self, key: &str) -> Arc<str> {
        self.translate(key).unwrap_or_else(|| Arc::from(key))
    }

    pub fn tr_with(&self, key: &str, args: &Args<'_>) -> Arc<str> {
        self.translate_with(key, args)
            .unwrap_or_else(|| Arc::from(key))
    }
}

fn resolve_chain(
    catalogs: &BTreeMap<Locale, Shelf>,
    fallbacks: &[Locale],
    locale: &Locale,
    errors: &mut Vec<Error>,
) -> Vec<Locale> {
    let mut queue: VecDeque<Locale> = VecDeque::with_capacity(1 + fallbacks.len());
    queue.push_back(locale.clone());
    queue.extend(fallbacks.iter().cloned());

    let mut chain: Vec<Locale> = Vec::new();
    while let Some(requested) = queue.pop_front() {
        for candidate in requested.ancestry() {
            let Some(shelf) = catalogs.get(&candidate) else {
                continue;
            };
            if chain.contains(&candidate) {
                continue;
            }
            let catalog = match shelf.open() {
                Ok(catalog) => catalog,
                Err(error) => {
                    errors.push(error);
                    continue;
                }
            };
            if let Some(fallback) = catalog.fallback() {
                queue.push_back(fallback.clone());
            }
            chain.push(candidate);
        }
    }
    chain
}

impl Default for I18n {
    fn default() -> Self {
        Self::empty()
    }
}
