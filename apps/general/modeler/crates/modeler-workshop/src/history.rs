use std::fmt::Write as _;

use modeler_assistant::{HistoryOrder, Travel};
use modeler_project::{Author, Entry, VersionId};
use rikka_tool::Reply;

use crate::difference::difference;
use crate::workshop::Desk;
use crate::{Told, words};

const MOST_ENTRIES: usize = 60;

fn listed(entries: &[Entry], current: VersionId) -> String {
    let hidden = entries.len().saturating_sub(MOST_ENTRIES);
    let mut text = String::new();
    if hidden > 0 {
        let _ = writeln!(text, "({hidden} older entries)");
    }
    let mut before = None;
    for entry in &entries[hidden..] {
        let _ = write!(text, "{} \"{}\"", entry.id, entry.name);
        if entry.author == Author::Person {
            text.push_str(" by the person");
        }
        if let Some(parent) = entry.parent
            && before != Some(parent)
        {
            let _ = write!(text, " (made from {parent})");
        }
        if entry.is_saved {
            text.push_str(" (saved)");
        }
        if entry.id == current {
            text.push_str(" ← here");
        }
        text.push('\n');
        before = Some(entry.id);
    }
    text.trim_end().to_owned()
}

impl Desk {
    fn entry(&self, id: VersionId) -> Told<Entry> {
        let entries = self.project()?.history();
        let found = entries.into_iter().find(|entry| entry.id == id);
        found.ok_or_else(|| format!("the history has no entry {id}"))
    }

    pub(crate) fn travel(&mut self, order: HistoryOrder) -> Told<Reply> {
        let project = self.project()?;
        let current = project.current();
        let steps = order.steps.unwrap_or(1).max(1);
        let needed = |what: &str| order.index.ok_or_else(|| format!("`{what}` needs `index`"));
        let to = match order.action {
            Travel::List => return Ok(Reply::new(listed(&project.history(), current))),
            Travel::Compare => {
                let to = order.to.unwrap_or(current);
                let from = match order.index {
                    Some(from) => from,
                    None => self
                        .entry(to)?
                        .parent
                        .ok_or_else(|| format!("nothing came before entry {to}"))?,
                };
                let before = project.version(from).map_err(words)?;
                let after = project.version(to).map_err(words)?;
                return Ok(Reply::new(format!(
                    "From entry {from} to {to}:\n{}",
                    difference(&before, &after)?
                )));
            }
            Travel::TakeBack => return self.take_back(needed("take-back")?),
            Travel::Restore => return self.restore(needed("restore")?, &order),
            Travel::Undo => project.earlier(steps).ok_or("there is nothing to undo")?,
            Travel::Redo => project.later(steps).ok_or("there is nothing to redo")?,
            Travel::Revisit => needed("revisit")?,
        };
        self.project_mut()?.travel(to).map_err(words)?;
        self.show();
        let entry = self.entry(to)?;
        Ok(Reply::new(format!(
            "Now at entry {to}, \"{}\".",
            entry.name
        )))
    }

    fn take_back(&mut self, id: VersionId) -> Told<Reply> {
        let entry = self.entry(id)?;
        let document = self.project()?.without(id).map_err(words)?;
        self.replaced(&format!("Without \"{}\"", entry.name), document)
    }

    fn restore(&mut self, id: VersionId, order: &HistoryOrder) -> Told<Reply> {
        let place = order.part.as_ref().ok_or("`restore` needs `part`")?;
        let entry = self.entry(id)?;
        let document = self.project()?.with_part_of(id, place).map_err(words)?;
        self.replaced(&format!("{place} of \"{}\"", entry.name), document)
    }

    fn replaced(&mut self, name: &str, document: rikka_rk3d::Document) -> Told<Reply> {
        let before = self.document()?;
        if !self.keep(name, document, &[&before])? {
            return Ok(Reply::new("Nothing changed: the model is as it was."));
        }
        let after = self.document()?;
        Ok(Reply::new(format!(
            "Done: \"{name}\".\n{}",
            difference(&before, &after)?
        )))
    }
}
