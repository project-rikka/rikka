use std::fmt;

use tree_sitter as ts;

use crate::grammar::Grammar;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Construct {
    pub kind_id: u16,
    pub line: usize,
}

pub struct SyntaxTree {
    tree: ts::Tree,
    indents: Vec<Option<usize>>,
}

impl Grammar {
    #[must_use]
    pub fn syntax_tree(self, text: &str) -> Option<SyntaxTree> {
        let tree = self.parse(text)?;
        let indents = text
            .split('\n')
            .map(|line| line.bytes().position(|byte| byte != b' ' && byte != b'\t'))
            .collect();
        Some(SyntaxTree { tree, indents })
    }
}

impl SyntaxTree {
    #[must_use]
    pub fn enclosing(&self, line: usize) -> Vec<Construct> {
        let Some(row) = line.checked_sub(1) else {
            return Vec::new();
        };
        let Some(column) = self.indents.get(row).copied().flatten() else {
            return Vec::new();
        };
        let root = self.tree.root_node();
        let mut node = root.named_descendant_for_point_range(
            ts::Point::new(row, column),
            ts::Point::new(row, column + 1),
        );
        let mut chain = Vec::new();
        while let Some(current) = node.filter(|current| current.id() != root.id()) {
            if current.is_named() && !current.is_error() && !current.is_missing() {
                chain.push(Construct {
                    kind_id: current.kind_id(),
                    line: current.start_position().row + 1,
                });
            }
            node = current.parent();
        }
        chain
    }
}

impl fmt::Debug for SyntaxTree {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SyntaxTree")
            .field("lines", &self.indents.len())
            .finish_non_exhaustive()
    }
}
