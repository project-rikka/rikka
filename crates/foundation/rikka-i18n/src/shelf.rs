use std::path::Path;
use std::sync::OnceLock;

use rikka_i18n_catalog::{Catalog, Error, Locale, Result};

#[derive(Debug)]
pub(crate) enum Source {
    Parsed(Catalog),
    Embedded {
        name: &'static str,
        text: &'static str,
    },
}

impl Source {
    pub(crate) fn named_locale(name: &str) -> Option<Locale> {
        Path::new(name).file_stem()?.to_str()?.parse().ok()
    }
}

#[derive(Debug)]
pub(crate) struct Shelf {
    locale: Locale,
    sources: Vec<Source>,
    catalog: OnceLock<Catalog>,
}

impl Shelf {
    pub(crate) fn new(locale: Locale, mut sources: Vec<Source>) -> Shelf {
        let catalog = OnceLock::new();
        if let [Source::Parsed(_)] = sources.as_slice()
            && let Some(Source::Parsed(parsed)) = sources.pop()
        {
            let _ = catalog.set(parsed);
        }
        Shelf {
            locale,
            sources,
            catalog,
        }
    }

    pub(crate) fn opened(&self) -> Option<&Catalog> {
        self.catalog.get()
    }

    pub(crate) fn open(&self) -> Result<&Catalog> {
        if let Some(catalog) = self.catalog.get() {
            return Ok(catalog);
        }
        let mut merged: Option<Catalog> = None;
        for source in &self.sources {
            let catalog = match source {
                Source::Parsed(catalog) => catalog.clone(),
                Source::Embedded { name, text } => {
                    let catalog = Catalog::parse(name, text)?;
                    if catalog.locale() != &self.locale {
                        return Err(Error::MisnamedLocale {
                            source_name: (*name).to_owned(),
                            locale: catalog.locale().clone(),
                        });
                    }
                    catalog
                }
            };
            match &mut merged {
                Some(merged) => merged.merge(catalog),
                None => merged = Some(catalog),
            }
        }
        Ok(self.catalog.get_or_init(|| merged.unwrap_or_default()))
    }
}
