use std::collections::{HashMap, HashSet};

use browser_devtools::{ActorId, Children, DOCUMENT_NODE, Mutation, NodeForm};

pub(crate) const PAGE: u32 = 100;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ChildList {
    pub(crate) ids: Vec<ActorId>,
    pub(crate) more_before: bool,
    pub(crate) more_after: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RowKind {
    Open,
    Close,
    More { before: bool },
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MarkupRow {
    pub(crate) node: ActorId,
    pub(crate) depth: usize,
    pub(crate) kind: RowKind,
    pub(crate) expandable: bool,
    pub(crate) expanded: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Markup {
    nodes: HashMap<ActorId, NodeForm>,
    children: HashMap<ActorId, ChildList>,
    expanded: HashSet<ActorId>,
    root: Option<ActorId>,
}

impl Markup {
    pub(crate) fn new(root: NodeForm) -> Markup {
        let mut markup = Markup {
            root: Some(root.actor.clone()),
            ..Markup::default()
        };
        markup.expanded.insert(root.actor.clone());
        markup.insert(root);
        markup
    }

    pub(crate) fn root(&self) -> Option<&ActorId> {
        self.root.as_ref()
    }

    pub(crate) fn node(&self, actor: &ActorId) -> Option<&NodeForm> {
        self.nodes.get(actor)
    }

    pub(crate) fn insert(&mut self, form: NodeForm) {
        if let Some(inline) = &form.inline_text_child {
            self.nodes.insert(inline.actor.clone(), (**inline).clone());
        }
        self.nodes.insert(form.actor.clone(), form);
    }

    pub(crate) fn is_expanded(&self, actor: &ActorId) -> bool {
        self.expanded.contains(actor)
    }

    pub(crate) fn children_of(&self, actor: &ActorId) -> Option<&ChildList> {
        self.children.get(actor)
    }

    pub(crate) fn set_children(&mut self, parent: &ActorId, children: Children) {
        let ids = children
            .nodes
            .iter()
            .map(|node| node.actor.clone())
            .collect();
        for node in children.nodes {
            self.insert(node);
        }
        self.children.insert(
            parent.clone(),
            ChildList {
                ids,
                more_before: !children.has_first,
                more_after: !children.has_last,
            },
        );
    }

    pub(crate) fn extend_children(&mut self, parent: &ActorId, children: Children, after: bool) {
        let mut list = self.children.remove(parent).unwrap_or_default();
        let fresh: Vec<ActorId> = children
            .nodes
            .iter()
            .map(|node| node.actor.clone())
            .filter(|actor| !list.ids.contains(actor))
            .collect();
        for node in children.nodes {
            self.insert(node);
        }
        match after {
            true => {
                list.ids.extend(fresh);
                list.more_after = !children.has_last;
            }
            false => {
                let mut ids = fresh;
                ids.extend(list.ids);
                list.ids = ids;
                list.more_before = !children.has_first;
            }
        }
        self.children.insert(parent.clone(), list);
    }

    pub(crate) fn expand(&mut self, actor: &ActorId) -> bool {
        self.expanded.insert(actor.clone());
        !self.children.contains_key(actor)
    }

    pub(crate) fn collapse(&mut self, actor: &ActorId) {
        self.expanded.remove(actor);
    }

    pub(crate) fn collapse_all(&mut self, actor: &ActorId) {
        let mut stack = vec![actor.clone()];
        while let Some(current) = stack.pop() {
            self.expanded.remove(&current);
            if let Some(children) = self.children.get(&current) {
                stack.extend(children.ids.iter().cloned());
            }
        }
    }

    pub(crate) fn adopt_parents(&mut self, parents: Vec<NodeForm>) {
        for parent in parents {
            self.insert(parent);
        }
    }

    pub(crate) fn ancestors(&self, actor: &ActorId) -> Vec<ActorId> {
        let mut ancestors = Vec::new();
        let mut current = self.nodes.get(actor).and_then(|node| node.parent.clone());
        while let Some(parent) = current {
            if ancestors.contains(&parent) {
                break;
            }
            current = self.nodes.get(&parent).and_then(|node| node.parent.clone());
            ancestors.push(parent);
        }
        ancestors
    }

    pub(crate) fn apply(&mut self, mutation: &Mutation) -> Option<ActorId> {
        match mutation {
            Mutation::Attribute {
                target,
                name,
                value,
            } => {
                let node = self.nodes.get_mut(target)?;
                node.attrs.retain(|attribute| attribute.name != *name);
                if let Some(value) = value {
                    node.attrs.push(browser_devtools::Attribute {
                        name: name.clone(),
                        value: value.clone(),
                    });
                }
                None
            }
            Mutation::CharacterData { target, value } => {
                if let Some(node) = self.nodes.get_mut(target) {
                    node.node_value = Some(value.clone());
                }
                None
            }
            Mutation::ChildList {
                target,
                num_children,
                inline_text_child,
                ..
            } => {
                if let Some(node) = self.nodes.get_mut(target) {
                    node.num_children = *num_children;
                    node.inline_text_child = inline_text_child.clone().map(Box::new);
                }
                if let Some(inline) = inline_text_child {
                    self.nodes.insert(inline.actor.clone(), inline.clone());
                }
                self.children.remove(target);
                self.expanded.contains(target).then(|| target.clone())
            }
            Mutation::InlineTextChild { target, child } => {
                if let Some(node) = self.nodes.get_mut(target) {
                    node.inline_text_child = child.clone().map(Box::new);
                }
                if let Some(child) = child {
                    self.nodes.insert(child.actor.clone(), child.clone());
                }
                None
            }
            Mutation::Events {
                target,
                has_listeners,
            } => {
                if let Some(node) = self.nodes.get_mut(target) {
                    node.has_event_listeners = *has_listeners;
                }
                None
            }
            Mutation::PseudoClassLock { target, locks } => {
                if let Some(node) = self.nodes.get_mut(target) {
                    node.pseudo_class_locks = locks.clone();
                }
                None
            }
            Mutation::Unretained { target } => {
                self.nodes.remove(target);
                self.children.remove(target);
                None
            }
            Mutation::Reloaded { target } => {
                self.children.remove(target);
                self.expanded.contains(target).then(|| target.clone())
            }
            Mutation::Other { .. } => None,
        }
    }

    pub(crate) fn rows(&self) -> Vec<MarkupRow> {
        let mut rows = Vec::new();
        if let Some(root) = &self.root {
            match self.nodes.get(root).map(|node| node.node_type) {
                Some(DOCUMENT_NODE) => self.child_rows(root, 0, &mut rows),
                _ => self.flatten(root, 0, &mut rows),
            }
        }
        rows
    }

    fn child_rows(&self, parent: &ActorId, depth: usize, rows: &mut Vec<MarkupRow>) {
        let Some(list) = self.children.get(parent) else {
            return;
        };
        if list.more_before {
            rows.push(MarkupRow {
                node: parent.clone(),
                depth,
                kind: RowKind::More { before: true },
                expandable: false,
                expanded: false,
            });
        }
        for child in &list.ids {
            self.flatten(child, depth, rows);
        }
        if list.more_after {
            rows.push(MarkupRow {
                node: parent.clone(),
                depth,
                kind: RowKind::More { before: false },
                expandable: false,
                expanded: false,
            });
        }
    }

    fn flatten(&self, actor: &ActorId, depth: usize, rows: &mut Vec<MarkupRow>) {
        let Some(node) = self.nodes.get(actor) else {
            return;
        };
        let expandable = is_expandable(node);
        let expanded = expandable && self.expanded.contains(actor);
        rows.push(MarkupRow {
            node: actor.clone(),
            depth,
            kind: RowKind::Open,
            expandable,
            expanded,
        });
        if !expanded {
            return;
        }
        self.child_rows(actor, depth + 1, rows);
        if node.is_element() && !is_void(node) {
            rows.push(MarkupRow {
                node: actor.clone(),
                depth,
                kind: RowKind::Close,
                expandable: false,
                expanded: false,
            });
        }
    }

    pub(crate) fn search_label(&self, actor: &ActorId) -> String {
        self.nodes
            .get(actor)
            .map(NodeForm::selector_label)
            .unwrap_or_default()
    }
}

pub(crate) fn is_expandable(node: &NodeForm) -> bool {
    (node.num_children > 0 && node.inline_text_child.is_none())
        || node.use_child_target_to_fetch_children
}

const VOID: [&str; 14] = [
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

pub(crate) fn is_void(node: &NodeForm) -> bool {
    node.is_in_html_document && VOID.contains(&node.tag().as_str())
}
