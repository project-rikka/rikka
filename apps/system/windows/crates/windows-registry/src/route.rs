use crate::fold;
use crate::hive::Hive;
use crate::import::{Imported, Operation, RegFile};
use crate::key::{KeyPath, owned_components};

const MAX_LINK_DEPTH: usize = 16;

const REGISTRY_ROOT: &str = "Registry";

pub(crate) trait Mounts {
    fn count(&self) -> usize;
    fn base(&self, index: usize) -> &[String];
    fn hive(&self, index: usize) -> &Hive;
    fn hive_mut(&mut self, index: usize) -> &mut Hive;
}

#[derive(Debug)]
pub(crate) struct Located {
    pub(crate) index: usize,
    pub(crate) path: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Follow {
    Whole,
    Parents,
}

pub(crate) fn locate(mounts: &impl Mounts, key: &KeyPath, follow: Follow) -> Option<Located> {
    let mut absolute = key.absolute();
    for _ in 0..MAX_LINK_DEPTH {
        let located = mount(mounts, &absolute)?;
        let hive = mounts.hive(located.index);
        let followed = match follow {
            Follow::Whole => located.path.len(),
            Follow::Parents => located.path.len().saturating_sub(1),
        };
        let link = (1..=followed).find_map(|depth| {
            hive.link_target(&located.path[..depth])
                .and_then(|target| registry_path(&target))
                .map(|target| (depth, target))
        });
        match link {
            Some((depth, target)) => {
                absolute = target
                    .into_iter()
                    .chain(located.path[depth..].iter().cloned())
                    .collect();
            }
            None => return Some(located),
        }
    }
    None
}

pub(crate) fn import(mounts: &mut impl Mounts, file: &RegFile) -> Imported {
    let mut imported = Imported::default();
    for operation in file.operations() {
        let key = operation.key();
        let follow = match operation {
            Operation::DeleteKey(_) => Follow::Parents,
            _ => Follow::Whole,
        };
        let Some(located) = locate(mounts, key, follow) else {
            imported.skipped.push(key.clone());
            continue;
        };
        let hive = mounts.hive_mut(located.index);
        match operation {
            Operation::CreateKey(_) => {
                hive.create_key_at(located.path);
            }
            Operation::DeleteKey(_) => {
                if located.path.is_empty() {
                    imported.skipped.push(key.clone());
                    continue;
                }
                hive.delete_key_at(&located.path);
            }
            Operation::SetValue { name, value, .. } => hive.set_value_at(located.path, name, value),
            Operation::DeleteValue { name, .. } => {
                hive.delete_value_at(&located.path, name);
            }
        }
        imported.applied += 1;
    }
    imported
}

fn mount(mounts: &impl Mounts, absolute: &[String]) -> Option<Located> {
    (0..mounts.count())
        .filter(|&index| fold::starts_with(absolute, mounts.base(index)))
        .max_by_key(|&index| mounts.base(index).len())
        .map(|index| Located {
            index,
            path: absolute[mounts.base(index).len()..].to_vec(),
        })
}

fn registry_path(target: &str) -> Option<Vec<String>> {
    let mut components = owned_components(target);
    if !components
        .first()
        .is_some_and(|first| fold::same(first, REGISTRY_ROOT))
    {
        return None;
    }
    components.remove(0);
    Some(components)
}
