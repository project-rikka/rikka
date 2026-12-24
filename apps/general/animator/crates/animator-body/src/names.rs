use std::collections::HashMap;

use rikka_humanoid::folded_name;

pub(crate) struct Names {
    first: HashMap<String, usize>,
}

impl Names {
    pub(crate) fn new<'a>(names: impl Iterator<Item = &'a str>) -> Self {
        let mut first = HashMap::new();
        for (index, name) in names.enumerate() {
            first.entry(folded_name(name)).or_insert(index);
        }
        Self { first }
    }

    pub(crate) fn find(&self, candidates: &[String]) -> Option<usize> {
        candidates
            .iter()
            .find_map(|candidate| self.first.get(&folded_name(candidate)).copied())
    }
}
