use std::path::{Path, PathBuf};

use rikka_file_format::JsonFormat;
use serde::{Deserialize, Serialize};

use crate::{Address, document};

const FORMAT: JsonFormat = JsonFormat::new("rikka-social-saves");
const FILE: &str = "saves.json";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Saved {
    pub service: String,
    pub address: Address,
    pub title: String,
    pub detail: String,
    pub picture: Option<String>,
    pub at: i64,
}

#[derive(Debug)]
pub struct Saves {
    file: PathBuf,
    items: Vec<Saved>,
}

impl Saves {
    #[must_use]
    pub fn open(folder: &Path) -> Saves {
        let file = folder.join(FILE);
        let items = document::load(FORMAT, folder, FILE, "saved items");
        Saves { file, items }
    }

    pub fn save(&self) -> Result<(), rikka_file_format::Error> {
        FORMAT.save(&self.file, &self.items)
    }

    #[must_use]
    pub fn items(&self) -> &[Saved] {
        &self.items
    }

    #[must_use]
    pub fn contains(&self, url: &str) -> bool {
        self.items.iter().any(|saved| saved.address.url == url)
    }

    pub fn add(&mut self, saved: Saved) -> bool {
        if self.contains(&saved.address.url) {
            return false;
        }
        let at = self
            .items
            .iter()
            .position(|known| known.at <= saved.at)
            .unwrap_or(self.items.len());
        self.items.insert(at, saved);
        true
    }

    pub fn remove(&mut self, url: &str) -> Option<Saved> {
        let at = self
            .items
            .iter()
            .position(|saved| saved.address.url == url)?;
        Some(self.items.remove(at))
    }

    pub fn adopt(&mut self, found: impl IntoIterator<Item = Saved>) -> usize {
        found
            .into_iter()
            .map(|saved| usize::from(self.add(saved)))
            .sum()
    }
}
