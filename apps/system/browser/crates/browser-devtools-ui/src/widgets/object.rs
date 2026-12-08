use std::future::Future;
use std::pin::Pin;

use browser_devtools::{Client, EnumOptions, Grip, ObjectFront, Property, PropertyIterator};
use rikka_app::prelude::*;
use rikka_theme::Token;

use crate::widgets::reps::{self, Mode};
use crate::widgets::{ROW, tree};

const BUCKET: u64 = 100;
const ARRAY_BUCKET_THRESHOLD: u64 = 100;

#[derive(Clone, Debug)]
enum Kind {
    Value(Grip),
    Getter(Option<Grip>),
    Bucket {
        iterator: PropertyIterator,
        start: u64,
        count: u64,
    },
    Entries(Grip),
    Group,
}

#[derive(Clone, Debug)]
struct Node {
    name: String,
    kind: Kind,
    depth: usize,
    children: Option<Vec<usize>>,
    expanded: bool,
    loading: bool,
    special: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct NodeId(usize);

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Row {
    pub(crate) id: NodeId,
    pub(crate) depth: usize,
    pub(crate) name: String,
    pub(crate) value: Option<reps::Rep>,
    pub(crate) expandable: bool,
    pub(crate) expanded: bool,
    pub(crate) loading: bool,
    pub(crate) special: bool,
    pub(crate) object: Option<browser_devtools::ActorId>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ObjectTree {
    nodes: Vec<Node>,
    roots: Vec<usize>,
}

pub(crate) type Loading =
    Pin<Box<dyn Future<Output = browser_devtools::Result<Vec<Child>>> + Send>>;

#[derive(Clone, Debug)]
pub(crate) struct Child {
    name: String,
    kind: ChildKind,
    special: bool,
}

#[derive(Clone, Debug)]
enum ChildKind {
    Value(Grip),
    Getter(Option<Grip>),
    Bucket(PropertyIterator, u64, u64),
    Entries(Grip),
}

impl Child {
    fn value(name: impl Into<String>, grip: Grip) -> Child {
        Child {
            name: name.into(),
            kind: ChildKind::Value(grip),
            special: false,
        }
    }

    fn special(name: impl Into<String>, grip: Grip) -> Child {
        Child {
            name: name.into(),
            kind: ChildKind::Value(grip),
            special: true,
        }
    }
}

impl ObjectTree {
    pub(crate) fn new(roots: impl IntoIterator<Item = (String, Grip)>) -> ObjectTree {
        let mut tree = ObjectTree::default();
        for (name, grip) in roots {
            let id = tree.nodes.len();
            tree.nodes.push(Node {
                name,
                kind: Kind::Value(grip),
                depth: 0,
                children: None,
                expanded: false,
                loading: false,
                special: false,
            });
            tree.roots.push(id);
        }
        tree
    }

    pub(crate) fn groups(
        groups: impl IntoIterator<Item = (String, Vec<(String, Grip)>, bool)>,
    ) -> ObjectTree {
        let mut tree = ObjectTree::default();
        for (name, members, expanded) in groups {
            let id = tree.nodes.len();
            tree.nodes.push(Node {
                name,
                kind: Kind::Group,
                depth: 0,
                children: None,
                expanded,
                loading: false,
                special: false,
            });
            tree.roots.push(id);
            tree.loaded(
                NodeId(id),
                members
                    .into_iter()
                    .map(|(name, grip)| Child::value(name, grip))
                    .collect(),
            );
        }
        tree
    }

    pub(crate) fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        for root in &self.roots {
            self.flatten(*root, &mut rows);
        }
        rows
    }

    fn flatten(&self, id: usize, rows: &mut Vec<Row>) {
        let node = &self.nodes[id];
        let (value, expandable, object) = match &node.kind {
            Kind::Value(grip) => (
                Some(reps::render(grip, Mode::Short)),
                grip.is_expandable(),
                grip.object().map(|object| object.actor.clone()),
            ),
            Kind::Getter(Some(grip)) => (
                Some(reps::render(grip, Mode::Short)),
                grip.is_expandable(),
                None,
            ),
            Kind::Getter(None) => (None, false, None),
            Kind::Bucket { .. } | Kind::Entries(_) | Kind::Group => (None, true, None),
        };
        rows.push(Row {
            id: NodeId(id),
            depth: node.depth,
            name: node.name.clone(),
            value,
            expandable,
            expanded: node.expanded,
            loading: node.loading,
            special: node.special,
            object,
        });
        if node.expanded
            && let Some(children) = &node.children
        {
            for child in children {
                self.flatten(*child, rows);
            }
        }
    }

    pub(crate) fn toggle(&mut self, id: NodeId, client: &Client) -> Option<(NodeId, Loading)> {
        let node = self.nodes.get_mut(id.0)?;
        node.expanded = !node.expanded;
        if !node.expanded || node.children.is_some() || node.loading {
            return None;
        }
        node.loading = true;
        let loading = load(&node.kind, client)?;
        Some((id, loading))
    }

    pub(crate) fn expand_all_roots(&mut self, client: &Client) -> Vec<(NodeId, Loading)> {
        let roots = self.roots.clone();
        roots
            .into_iter()
            .filter_map(|root| {
                let expanded = self.nodes[root].expanded;
                match expanded {
                    true => None,
                    false => self.toggle(NodeId(root), client),
                }
            })
            .collect()
    }

    pub(crate) fn loaded(&mut self, id: NodeId, children: Vec<Child>) {
        let Some(depth) = self.nodes.get(id.0).map(|node| node.depth + 1) else {
            return;
        };
        let mut ids = Vec::with_capacity(children.len());
        for child in children {
            ids.push(self.nodes.len());
            self.nodes.push(Node {
                name: child.name,
                kind: match child.kind {
                    ChildKind::Value(grip) => Kind::Value(grip),
                    ChildKind::Getter(grip) => Kind::Getter(grip),
                    ChildKind::Bucket(iterator, start, count) => Kind::Bucket {
                        iterator,
                        start,
                        count,
                    },
                    ChildKind::Entries(grip) => Kind::Entries(grip),
                },
                depth,
                children: None,
                expanded: false,
                loading: false,
                special: child.special,
            });
        }
        let node = &mut self.nodes[id.0];
        node.children = Some(ids);
        node.loading = false;
    }

    pub(crate) fn settle(&mut self, id: NodeId, children: browser_devtools::Result<Vec<Child>>) {
        match children {
            Ok(children) => self.loaded(id, children),
            Err(error) => {
                tracing::warn!(%error, "failed to load object properties");
                if let Some(node) = self.nodes.get_mut(id.0) {
                    node.loading = false;
                    node.expanded = false;
                }
            }
        }
    }
}

fn load(kind: &Kind, client: &Client) -> Option<Loading> {
    match kind {
        Kind::Value(Grip::Object(object)) | Kind::Getter(Some(Grip::Object(object))) => Some(
            Box::pin(load_object(client.clone(), Grip::Object(object.clone()))),
        ),
        Kind::Value(Grip::MapEntry { key, value }) => {
            let children = vec![
                Child::special("<key>", (**key).clone()),
                Child::special("<value>", (**value).clone()),
            ];
            Some(Box::pin(async move { Ok(children) }))
        }
        Kind::Value(Grip::String(text)) => {
            let fetch = text.fetch(client);
            Some(Box::pin(async move {
                Ok(vec![Child::value(
                    String::new(),
                    Grip::String(browser_devtools::LongString::Short(fetch.await?)),
                )])
            }))
        }
        Kind::Bucket {
            iterator,
            start,
            count,
        } => {
            let slice = iterator.slice(*start, *count);
            Some(Box::pin(async move { Ok(properties(slice.await?)) }))
        }
        Kind::Entries(Grip::Object(object)) => {
            let entries = object.front(client).enum_entries();
            Some(Box::pin(async move {
                let iterator = entries.await?;
                Ok(properties(iterator.all().await?))
            }))
        }
        _ => None,
    }
}

fn properties(properties: Vec<Property>) -> Vec<Child> {
    properties
        .into_iter()
        .map(
            |property| match (property.descriptor.value, property.descriptor.getter) {
                (Some(value), _) => Child::value(property.name, value),
                (None, getter) => Child {
                    name: property.name,
                    kind: ChildKind::Getter(
                        getter.filter(|getter| !matches!(getter, Grip::Undefined)),
                    ),
                    special: false,
                },
            },
        )
        .collect()
}

fn sort_key(name: &str) -> (u8, u64, String) {
    match name.parse::<u64>() {
        Ok(index) => (0, index, String::new()),
        Err(_) => (1, 0, name.to_owned()),
    }
}

async fn load_object(client: Client, grip: Grip) -> browser_devtools::Result<Vec<Child>> {
    let Grip::Object(object) = grip else {
        return Ok(Vec::new());
    };
    let front: ObjectFront = object.front(&client);
    let length = object
        .preview_field("length")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or_default();
    let mut children = Vec::new();
    if object.preview_kind() == Some("ArrayLike") && length > ARRAY_BUCKET_THRESHOLD {
        let indexed = front
            .enum_properties(EnumOptions {
                indexed_only: true,
                named_only: false,
            })
            .await?;
        let mut start = 0;
        while start < indexed.count {
            let count = BUCKET.min(indexed.count - start);
            children.push(Child {
                name: format!("[{}…{}]", start, start + count - 1),
                kind: ChildKind::Bucket(indexed.clone(), start, count),
                special: false,
            });
            start += count;
        }
        let named = front
            .enum_properties(EnumOptions {
                indexed_only: false,
                named_only: true,
            })
            .await?;
        children.extend(properties(named.all().await?));
    } else {
        let loaded = front.properties().await?;
        let mut own = properties(loaded.own);
        own.sort_by_key(|child| sort_key(&child.name));
        children.extend(own);
        children.extend(properties(loaded.getters));
        children.extend(properties(loaded.symbols));
        if object.preview_kind() == Some("MapLike") {
            children.push(Child {
                name: "<entries>".into(),
                kind: ChildKind::Entries(Grip::Object(object.clone())),
                special: true,
            });
        }
        if object.class == "Promise"
            && let Ok(state) = front.promise_state().await
        {
            children.push(Child::special(
                "<state>",
                Grip::String(browser_devtools::LongString::Short(state.state)),
            ));
            if let Some(value) = state.value {
                children.push(Child::special("<value>", value));
            }
            if let Some(reason) = state.reason {
                children.push(Child::special("<reason>", reason));
            }
        }
        if object.class == "Proxy"
            && let Ok((target, handler)) = front.proxy_slots().await
        {
            children.push(Child::special("<target>", target));
            children.push(Child::special("<handler>", handler));
        }
        if let Some(prototype) = loaded
            .prototype
            .filter(|prototype| !matches!(prototype, Grip::Null))
        {
            children.push(Child::special("<prototype>", prototype));
        }
    }
    Ok(children)
}

pub(crate) fn row_view<S: State>(row: &Row, toggle: impl Fn(&mut S, NodeId) + 'static) -> Element {
    let syntax = theme().syntax();
    let id = row.id;
    let twisty = row.expandable.then(|| tree::twisty(row.expanded).any());
    let name_color = match row.special {
        true => palette().text_muted,
        false => syntax.color(Token::Property),
    };
    let mut parts: Vec<Element> = Vec::new();
    if !row.name.is_empty() {
        parts.push(
            crate::widgets::code(format!("{}: ", row.name))
                .color(name_color)
                .any(),
        );
    }
    if let Some(value) = &row.value {
        parts.push(value.view().no_wrap().min_width(0.0).any());
    } else if !row.expandable {
        parts.push(crate::widgets::code("Getter").muted().any());
    }
    if row.loading {
        parts.push(spinner().extent(Length::px(10.0)).any());
    }
    let content = row_of(parts).align_items(Align::Center).min_width(0.0);
    let line = container(tree::row(row.depth, twisty, content.any()))
        .height(ROW)
        .fill_width();
    match row.expandable {
        true => line.on_press(move |state: &mut S| toggle(state, id)).any(),
        false => line.any(),
    }
}
