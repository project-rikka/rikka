use std::collections::HashMap;
use std::sync::Arc;

use nixpkgs_search::{Cancel, Catalog, Package, Result};
use rikka_app::prelude::*;

use crate::cancel_guard::CancelGuard;
use crate::listing::{Row, Rows};

#[derive(Debug)]
pub(super) struct Search {
    query: TextDocument,
    found: Rows,
    landed: String,
    everything: Option<Rows>,
    looked_up_attributes: Vec<String>,
    looked_up: bool,
    described: Vec<Arc<Package>>,
    described_at: HashMap<String, usize>,
    describing: CancelGuard,
}

impl Search {
    pub(super) fn new() -> Self {
        Self {
            query: TextDocument::new(""),
            found: Rows::default(),
            landed: String::new(),
            everything: None,
            looked_up_attributes: Vec::new(),
            looked_up: false,
            described: Vec::new(),
            described_at: HashMap::new(),
            describing: CancelGuard::default(),
        }
    }

    pub(super) fn query(&self) -> &TextDocument {
        &self.query
    }

    pub(super) fn query_text(&self) -> Option<String> {
        let text = self.query.text();
        (!text.trim().is_empty()).then_some(text)
    }

    pub(super) fn found(&self) -> &Rows {
        &self.found
    }

    pub(super) fn landed(&self) -> &str {
        &self.landed
    }

    pub(super) fn show_all(&mut self, catalog: &Catalog) {
        let everything = self
            .everything
            .get_or_insert_with(|| Arc::new(catalog.ids().map(Row::Cataloged).collect()));
        self.found = Arc::clone(everything);
        self.landed.clear();
    }

    pub(super) fn reset(&mut self) {
        self.everything = None;
        self.found = Rows::default();
        self.landed.clear();
    }

    pub(super) fn set_found(&mut self, landed: String, found: Rows) {
        self.landed = landed;
        self.found = found;
    }

    pub(super) fn looked_up(&self) -> bool {
        self.looked_up
    }

    pub(super) fn describe(&mut self, listed: Vec<String>) -> Option<Cancel> {
        if listed.is_empty() || listed == self.looked_up_attributes {
            return None;
        }
        self.looked_up_attributes = listed;
        Some(self.describing.renew())
    }

    pub(super) fn described(&mut self, described: Result<Vec<Package>>) -> Result<()> {
        self.looked_up = true;
        match described {
            Ok(packages) => {
                self.described = packages.into_iter().map(Arc::new).collect();
                self.described_at.clear();
                for (at, found) in self.described.iter().enumerate() {
                    self.described_at
                        .entry(found.attribute.clone())
                        .or_insert(at);
                }
                Ok(())
            }
            Err(error) => {
                self.looked_up_attributes.clear();
                Err(error)
            }
        }
    }

    pub(super) fn described_attributes(&self) -> Vec<String> {
        self.described
            .iter()
            .map(|found| found.attribute.clone())
            .collect()
    }

    pub(super) fn description(&self, attribute: &str) -> Option<&Arc<Package>> {
        self.described.get(*self.described_at.get(attribute)?)
    }
}

pub(super) fn found(catalog: &Catalog, text: &str) -> Rows {
    Arc::new(
        catalog
            .search(text)
            .into_iter()
            .map(Row::Cataloged)
            .collect(),
    )
}
