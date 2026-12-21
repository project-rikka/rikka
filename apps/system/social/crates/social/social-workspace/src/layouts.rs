use std::collections::{BTreeSet, HashSet, VecDeque};
use std::path::{Path, PathBuf};

use rikka_file_format::JsonFormat;
use serde::{Deserialize, Serialize};
use social_kit::{Address, document};

use crate::seats::SeatOrder;
use crate::tree::Tree;

const FORMAT: JsonFormat = JsonFormat::new("rikka-social-layouts");
const FILE: &str = "layouts.json";
const READ_KEPT: usize = 2000;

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
    quiet: bool,
    #[serde(default)]
    guests: BTreeSet<String>,
    #[serde(default)]
    seats: SeatOrder,
    #[serde(default)]
    read: VecDeque<String>,
}

#[derive(Debug)]
pub struct Layouts {
    file: PathBuf,
    stored: Stored,
    read: HashSet<String>,
}

impl Layouts {
    #[must_use]
    pub fn open(folder: &Path) -> Layouts {
        let file = folder.join(FILE);
        let stored: Stored = document::load(FORMAT, folder, FILE, "social layouts");
        let read = stored.read.iter().cloned().collect();
        Layouts { file, stored, read }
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
    pub fn has_read(&self, alert: &str) -> bool {
        self.read.contains(alert)
    }

    pub fn mark_read(&mut self, alerts: impl IntoIterator<Item = String>) -> bool {
        let mut added = false;
        for alert in alerts {
            if self.read.insert(alert.clone()) {
                self.stored.read.push_back(alert);
                added = true;
            }
        }
        while self.stored.read.len() > READ_KEPT {
            if let Some(forgotten) = self.stored.read.pop_front() {
                self.read.remove(&forgotten);
            }
        }
        added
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

    #[must_use]
    pub fn seats(&self) -> &SeatOrder {
        &self.stored.seats
    }

    pub fn set_seats(&mut self, seats: SeatOrder) {
        self.stored.seats = seats;
    }
}
