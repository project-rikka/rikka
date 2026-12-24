use rikka_polymesh::{Polymesh, VertexGroup};
use rustc_hash::FxHashMap;

/// Names for vertex groups that say which ones are each other's mirror image in the way the
/// mirror modifier reads them.
#[derive(Debug, Default)]
pub(crate) struct Sides {
    coded: FxHashMap<String, String>,
    plain: FxHashMap<String, String>,
}

impl Sides {
    /// Pairs up the groups of a mesh and adds the partners it lacks.
    pub(crate) fn pair(mesh: &mut Polymesh, partner: &dyn Fn(&str) -> Option<String>) -> Sides {
        let mut sides = Sides::default();
        let names: Vec<String> = mesh
            .vertex_groups
            .groups
            .iter()
            .map(|group| group.name.clone())
            .collect();
        for (index, name) in names.iter().enumerate() {
            if sides.coded.contains_key(name) {
                continue;
            }
            match partner(name).filter(|other| other != name) {
                Some(other) => {
                    if !names.contains(&other) {
                        let group = VertexGroup::new(other.clone());
                        mesh.vertex_groups.groups.push(group);
                    }
                    sides.name(name, format!("group {index}.L"));
                    sides.name(&other, format!("group {index}.R"));
                }
                None => sides.name(name, format!("group {index}")),
            }
        }
        sides.code(mesh);
        sides
    }

    fn name(&mut self, plain: &str, coded: String) {
        self.plain.insert(coded.clone(), plain.to_owned());
        self.coded.insert(plain.to_owned(), coded);
    }

    pub(crate) fn code(&self, mesh: &mut Polymesh) {
        rename(mesh, &self.coded);
    }

    pub(crate) fn decode(&self, mesh: &mut Polymesh) {
        rename(mesh, &self.plain);
    }
}

fn rename(mesh: &mut Polymesh, names: &FxHashMap<String, String>) {
    for group in &mut mesh.vertex_groups.groups {
        if let Some(name) = names.get(&group.name) {
            group.name.clone_from(name);
        }
    }
}
