use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::csv;
use crate::error::{Error, Result};
use crate::matching::{Entry, Probe, rank};
use crate::query::{Query, Suggestion};
use crate::record::{Record, UmuId};
use crate::store::Store;

const BOM: &str = "\u{feff}";
const SEPARATION: u8 = 15;
const NONE_CODENAME: &str = "none";

struct Columns {
    title: usize,
    store: usize,
    codename: usize,
    umu_id: usize,
    acronym: Option<usize>,
    notes: Option<usize>,
    executable: Option<usize>,
}

impl Columns {
    fn locate(header: &[String]) -> Result<Columns> {
        let names: Vec<String> = header
            .iter()
            .map(|cell| {
                let name = cell.split('(').next().unwrap_or_default();
                name.trim().to_lowercase()
            })
            .collect();
        let find = |wanted: &[&str]| {
            names
                .iter()
                .position(|name| wanted.contains(&name.as_str()))
        };
        let require = |wanted: &'static str| find(&[wanted]).ok_or(Error::MissingColumn(wanted));
        Ok(Columns {
            title: require("title")?,
            store: require("store")?,
            codename: require("codename")?,
            umu_id: require("umu_id")?,
            acronym: find(&["common acronym", "acronym"]),
            notes: find(&["note", "notes"]),
            executable: find(&["exe_strings", "exe_string"]),
        })
    }

    fn record(&self, row: &[String]) -> Option<Record> {
        let field = |at: usize| {
            row.get(at)
                .map(|text| text.trim())
                .filter(|text| !text.is_empty())
        };
        let optional = |at: Option<usize>| at.and_then(field).map(str::to_owned);
        let codename = field(self.codename)?;
        Some(Record {
            title: field(self.title)?.to_owned(),
            store: Store::from(field(self.store)?),
            codename: (!codename.eq_ignore_ascii_case(NONE_CODENAME)).then(|| codename.to_owned()),
            umu_id: field(self.umu_id)?.parse().ok()?,
            acronym: optional(self.acronym),
            notes: optional(self.notes),
            executable: optional(self.executable),
        })
    }
}

pub struct Database {
    records: Vec<Record>,
    entries: Vec<Entry>,
    by_umu_id: HashMap<String, Vec<usize>>,
    by_codename: HashMap<(Store, String), usize>,
    skipped: usize,
}

impl Database {
    pub fn parse(csv: impl AsRef<[u8]>) -> Result<Database> {
        let text = std::str::from_utf8(csv.as_ref()).map_err(|_| Error::NotUtf8)?;
        let mut rows = csv::rows(text.strip_prefix(BOM).unwrap_or(text))?.into_iter();
        let columns = Columns::locate(&rows.next().ok_or(Error::MissingColumn("title"))?)?;
        let mut records = Vec::new();
        let mut skipped = 0;
        for row in rows {
            match columns.record(&row) {
                Some(record) => records.push(record),
                None => {
                    skipped += 1;
                    tracing::warn!("skipped unusable umu database row: {row:?}");
                }
            }
        }
        if records.is_empty() {
            return Err(Error::Empty);
        }
        Ok(Database::new(records, skipped))
    }

    fn new(records: Vec<Record>, skipped: usize) -> Database {
        let mut by_umu_id: HashMap<String, Vec<usize>> = HashMap::new();
        let mut by_codename = HashMap::new();
        for (at, record) in records.iter().enumerate() {
            by_umu_id
                .entry(record.umu_id.as_str().to_lowercase())
                .or_default()
                .push(at);
            if let Some(codename) = &record.codename {
                by_codename
                    .entry((record.store.clone(), codename.to_lowercase()))
                    .or_insert(at);
            }
        }
        Database {
            entries: records.iter().map(Entry::new).collect(),
            records,
            by_umu_id,
            by_codename,
            skipped,
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.records.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    #[must_use]
    pub fn skipped(&self) -> usize {
        self.skipped
    }

    pub fn records(&self) -> impl Iterator<Item = &Record> {
        self.records.iter()
    }

    pub fn by_umu_id(&self, id: &UmuId) -> impl Iterator<Item = &Record> {
        self.by_umu_id
            .get(&id.as_str().to_lowercase())
            .into_iter()
            .flatten()
            .map(|at| &self.records[*at])
    }

    #[must_use]
    pub fn by_codename(&self, store: &Store, codename: &str) -> Option<&Record> {
        let key = (store.clone(), codename.trim().to_lowercase());
        self.by_codename.get(&key).map(|at| &self.records[*at])
    }

    #[must_use]
    pub fn suggest(&self, query: &Query) -> Vec<Suggestion> {
        self.suggestions(query, query.limit)
    }

    #[must_use]
    pub fn best_confident(&self, query: &Query) -> Option<Suggestion> {
        let mut found = self.suggestions(query, 2).into_iter();
        let best = found.next()?;
        let separated = found
            .next()
            .is_none_or(|next| best.score.value() - next.score.value() >= SEPARATION);
        (best.score.is_confident() && separated).then_some(best)
    }

    fn suggestions(&self, query: &Query, limit: usize) -> Vec<Suggestion> {
        let probe = Probe::new(query);
        if probe.is_empty() {
            return Vec::new();
        }
        let mut seen = HashSet::new();
        rank(&self.entries, &probe)
            .into_iter()
            .filter(|(_, at)| seen.insert(&self.records[*at].umu_id))
            .take(limit)
            .map(|(verdict, at)| Suggestion {
                record: self.records[at].clone(),
                score: verdict.score,
                reason: verdict.reason,
            })
            .collect()
    }
}

impl fmt::Debug for Database {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Database")
            .field("records", &self.records.len())
            .field("skipped", &self.skipped)
            .finish()
    }
}
