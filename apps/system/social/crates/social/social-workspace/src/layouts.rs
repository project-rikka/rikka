use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use rikka_file_format::JsonFormat;
use serde::{Deserialize, Serialize};
use social_kit::{Address, document};

use crate::tree::Tree;

const FORMAT: JsonFormat = JsonFormat::new("rikka-social-layouts");
const FILE: &str = "layouts.json";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Opened {
    Start,
    Service {
        service: String,
        address: Option<Address>,
    },
    Inbox,
    Alerts,
    Saved,
    Settings,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Stored {
    last: Option<Tree<Opened>>,
    seen: i64,
    quiet: bool,
    #[serde(default)]
    guests: BTreeSet<String>,
}

#[derive(Debug)]
pub struct Layouts {
    file: PathBuf,
    stored: Stored,
}

impl Layouts {
    #[must_use]
    pub fn open(folder: &Path) -> Layouts {
        let file = folder.join(FILE);
        let stored = document::load(FORMAT, folder, FILE, "social layouts");
        Layouts { file, stored }
    }

    pub fn save(&self) -> Result<(), rikka_file_format::Error> {
        FORMAT.save(&self.file, &self.stored)
    }

    #[must_use]
    pub fn last(&self) -> Option<&Tree<Opened>> {
        self.stored.last.as_ref()
    }

    pub fn remember(&mut self, tree: Tree<Opened>) {
        self.stored.last = Some(tree);
    }

    #[must_use]
    pub fn seen(&self) -> i64 {
        self.stored.seen
    }

    pub fn see(&mut self, until: i64) {
        self.stored.seen = self.stored.seen.max(until);
    }

    #[must_use]
    pub fn is_quiet(&self) -> bool {
        self.stored.quiet
    }

    pub fn set_quiet(&mut self, quiet: bool) {
        self.stored.quiet = quiet;
    }

    #[must_use]
    pub fn has_guest(&self, service: &str) -> bool {
        self.stored.guests.contains(service)
    }

    pub fn set_guest(&mut self, service: &str, added: bool) {
        match added {
            true => self.stored.guests.insert(service.to_owned()),
            false => self.stored.guests.remove(service),
        };
    }
}
