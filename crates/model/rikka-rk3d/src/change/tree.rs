use std::collections::BTreeMap;

use rustc_hash::FxHashSet;
use serde::Serialize;
use serde_json::{Map, Value};

use super::apply::PatchError;
use super::{Change, DocumentChange, Step};
use crate::document::Document;
use crate::error::{Error, Result};
use crate::reference::PartRef;
use crate::store::shared::{self, Shelf};
use crate::store::{PartFile, layout};

const IDENTITIES: [&str; 4] = ["key", "bone", "morph", "expression"];

pub(super) type Trees = BTreeMap<String, Value>;

impl Shelf for Trees {
    type Error = Error;

    fn put(&mut self, path: String, file: &impl Serialize) -> Result<()> {
        let tree = serde_json::to_value(file).map_err(|source| Error::Json {
            entry: path.clone(),
            source: source.into(),
        })?;
        self.insert(path, tree);
        Ok(())
    }
}

pub(super) fn documents(document: &Document) -> Result<Trees> {
    let mut trees = Trees::new();
    trees.put(layout::MODEL.to_owned(), &document.info)?;
    shared::put_all(document, &mut trees)?;
    for (place, part) in document.parts() {
        let file = PartFile::from_part(part).without_counts();
        trees.put(layout::part(&place), &file)?;
    }
    Ok(trees)
}

pub(super) fn compare(before: &Trees, after: &Trees) -> Vec<DocumentChange> {
    let mut names: Vec<&String> = before.keys().chain(after.keys()).collect();
    names.sort_unstable();
    names.dedup();
    names
        .into_iter()
        .filter_map(|name| {
            let mut changes = Vec::new();
            match (before.get(name), after.get(name)) {
                (Some(before), Some(after)) => {
                    difference(&mut Vec::new(), before, after, &mut changes);
                }
                (before, after) => changes.push(Change {
                    path: Vec::new(),
                    before: before.cloned(),
                    after: after.cloned(),
                }),
            }
            (!changes.is_empty()).then(|| DocumentChange {
                document: name.clone(),
                changes,
            })
        })
        .collect()
}

fn identity(value: &Value) -> Option<&str> {
    match value {
        Value::String(text) => Some(text),
        Value::Object(fields) => IDENTITIES
            .iter()
            .find_map(|field| fields.get(*field))
            .and_then(Value::as_str),
        _ => None,
    }
}

fn identities(list: &[Value]) -> Option<Vec<&str>> {
    let keys: Vec<&str> = list.iter().map(identity).collect::<Option<_>>()?;
    let distinct: FxHashSet<&str> = keys.iter().copied().collect();
    (distinct.len() == keys.len()).then_some(keys)
}

fn is_sorted_set(list: &[Value]) -> bool {
    list.iter().all(Value::is_string)
        && list.is_sorted_by(|one, other| one.as_str() < other.as_str())
}

fn difference(path: &mut Vec<Step>, before: &Value, after: &Value, changes: &mut Vec<Change>) {
    if before == after {
        return;
    }
    match (before, after) {
        (Value::Object(old), Value::Object(new)) => {
            fields(path, old, new, changes);
            return;
        }
        (Value::Array(old), Value::Array(new)) => {
            if let (Some(old_keys), Some(new_keys)) = (identities(old), identities(new)) {
                items(path, (old, &old_keys), (new, &new_keys), changes);
                return;
            }
        }
        _ => {}
    }
    changes.push(Change {
        path: path.clone(),
        before: Some(before.clone()),
        after: Some(after.clone()),
    });
}

fn fields(
    path: &mut Vec<Step>,
    old: &Map<String, Value>,
    new: &Map<String, Value>,
    changes: &mut Vec<Change>,
) {
    for name in old
        .keys()
        .chain(new.keys().filter(|name| !old.contains_key(*name)))
    {
        path.push(Step::Field(name.clone()));
        pair(path, old.get(name), new.get(name), changes);
        path.pop();
    }
}

fn pair(
    path: &mut Vec<Step>,
    before: Option<&Value>,
    after: Option<&Value>,
    changes: &mut Vec<Change>,
) {
    match (before, after) {
        (Some(before), Some(after)) => difference(path, before, after, changes),
        (before, after) => changes.push(Change {
            path: path.clone(),
            before: before.cloned(),
            after: after.cloned(),
        }),
    }
}

fn items(
    path: &mut Vec<Step>,
    (old, old_keys): (&[Value], &[&str]),
    (new, new_keys): (&[Value], &[&str]),
    changes: &mut Vec<Change>,
) {
    let find = |keys: &[&str], key: &str| keys.iter().position(|held| *held == key);
    let mut arranged: Vec<&str> = Vec::new();
    for (at, key) in old_keys.iter().enumerate() {
        let after = find(new_keys, key).map(|at| &new[at]);
        if after.is_some() {
            arranged.push(key);
        }
        path.push(Step::Item((*key).to_owned()));
        pair(path, Some(&old[at]), after, changes);
        path.pop();
    }
    for (at, key) in new_keys.iter().enumerate() {
        if find(old_keys, key).is_none() {
            arranged.push(key);
            path.push(Step::Item((*key).to_owned()));
            pair(path, None, Some(&new[at]), changes);
            path.pop();
        }
    }
    let is_set = is_sorted_set(old) && is_sorted_set(new);
    if arranged != new_keys && !is_set {
        let order = |keys: &[&str]| Some(Value::from(keys.to_vec()));
        path.push(Step::Order);
        changes.push(Change {
            path: path.clone(),
            before: order(old_keys),
            after: order(new_keys),
        });
        path.pop();
    }
}

pub(super) fn apply(trees: &mut Trees, changes: &[DocumentChange]) -> Result<(), PatchError> {
    for document in changes {
        for change in &document.changes {
            let conflict = || PatchError::Conflict {
                place: describe(&document.document, &change.path),
            };
            let applied = match change.path.as_slice() {
                [] => replace_document(trees, &document.document, change),
                path => trees
                    .get_mut(&document.document)
                    .and_then(|tree| apply_at(tree, path, change)),
            };
            applied.ok_or_else(conflict)?;
        }
    }
    Ok(())
}

pub(super) fn describe(document: &str, path: &[Step]) -> String {
    path.iter()
        .fold(document.to_owned(), |place, step| format!("{place}{step}"))
}

fn replace_document(trees: &mut Trees, name: &str, change: &Change) -> Option<()> {
    if trees.get(name) != change.before.as_ref() {
        return None;
    }
    match &change.after {
        Some(after) => trees.insert(name.to_owned(), after.clone()),
        None => trees.remove(name),
    };
    Some(())
}

fn apply_at(tree: &mut Value, path: &[Step], change: &Change) -> Option<()> {
    let (step, rest) = path.split_first()?;
    match step {
        Step::Field(name) => {
            let fields = tree.as_object_mut()?;
            if !rest.is_empty() {
                return apply_at(fields.get_mut(name)?, rest, change);
            }
            if fields.get(name) != change.before.as_ref() {
                return None;
            }
            match &change.after {
                Some(after) => fields.insert(name.clone(), after.clone()),
                None => fields.shift_remove(name),
            };
        }
        Step::Item(key) => {
            let list = tree.as_array_mut()?;
            let place = list
                .iter()
                .position(|item| identity(item) == Some(key.as_str()));
            if !rest.is_empty() {
                return apply_at(&mut list[place?], rest, change);
            }
            if place.map(|place| &list[place]) != change.before.as_ref() {
                return None;
            }
            match (place, &change.after) {
                (Some(place), Some(after)) => list[place] = after.clone(),
                (Some(place), None) => {
                    list.remove(place);
                }
                (None, Some(after)) => {
                    let place = match is_sorted_set(list) {
                        true => list.partition_point(|item| item.as_str() < after.as_str()),
                        false => list.len(),
                    };
                    list.insert(place, after.clone());
                }
                (None, None) => {}
            }
        }
        Step::Order => arrange(tree.as_array_mut()?, change)?,
    }
    Some(())
}

fn arrange(list: &mut Vec<Value>, change: &Change) -> Option<()> {
    let keys = |value: &Option<Value>| -> Option<Vec<String>> {
        value
            .as_ref()?
            .as_array()?
            .iter()
            .map(|key| key.as_str().map(str::to_owned))
            .collect()
    };
    let (before, after) = (keys(&change.before)?, keys(&change.after)?);
    let current: Vec<String> = identities(list)?.into_iter().map(str::to_owned).collect();
    let expected = before.iter().filter(|key| current.contains(key));
    let found = current.iter().filter(|key| before.contains(key));
    if !expected.eq(found) {
        return None;
    }
    let mut groups: Vec<(usize, Vec<Value>)> = Vec::new();
    for (key, item) in current.iter().zip(list.drain(..)) {
        match (
            after.iter().position(|wanted| wanted == key),
            groups.last_mut(),
        ) {
            (Some(place), _) => groups.push((place, vec![item])),
            (None, Some((_, group))) => group.push(item),
            (None, None) => groups.push((0, vec![item])),
        }
    }
    groups.sort_by_key(|(place, _)| *place);
    list.extend(groups.into_iter().flat_map(|(_, group)| group));
    Some(())
}

pub(super) fn part_paths(trees: &Trees) -> Vec<(String, PartRef)> {
    trees
        .keys()
        .filter_map(|path| match layout::place(path) {
            Some(layout::Place::Part(part)) => Some((path.clone(), part)),
            _ => None,
        })
        .collect()
}
