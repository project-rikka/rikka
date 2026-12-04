use crate::runtime::layout::{Layouts, Node};

#[derive(Debug, Default)]
pub(crate) struct Descents {
    pairs: Vec<(Node, Node)>,
}

impl Descents {
    pub(crate) fn gather_parents(&mut self, layouts: &Layouts, nodes: &[Node]) {
        self.pairs.clear();
        self.pairs.extend(
            nodes
                .iter()
                .filter_map(|&node| Some((layouts.parent(node)?, node))),
        );
        self.settle();
    }

    pub(crate) fn gather_paths(&mut self, layouts: &Layouts, origins: &[Node]) {
        self.pairs.clear();
        for &origin in origins {
            let mut at = origin;
            while let Some(parent) = layouts.parent(at) {
                self.pairs.push((parent, at));
                at = parent;
            }
        }
        self.settle();
    }

    fn settle(&mut self) {
        self.pairs
            .sort_unstable_by_key(|(parent, child)| (parent.slot(), child.slot()));
        self.pairs.dedup();
    }

    pub(crate) fn children(&self, parent: Node) -> impl Iterator<Item = Node> + '_ {
        let start = self
            .pairs
            .partition_point(|(held, _)| held.slot() < parent.slot());
        self.pairs[start..]
            .iter()
            .take_while(move |(held, _)| *held == parent)
            .map(|(_, child)| *child)
    }
}
