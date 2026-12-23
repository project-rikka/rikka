use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use serde_json::{Value, json};

use crate::Told;
use crate::tab::Tab;

const LONGEST_NAME: usize = 200;
const LONGEST_LINK: usize = 120;
const LONGEST: usize = 24_000;

const WORKABLE: [&str; 20] = [
    "button",
    "checkbox",
    "combobox",
    "ComboBoxSelect",
    "DisclosureTriangle",
    "gridcell",
    "link",
    "listbox",
    "menuitem",
    "menuitemcheckbox",
    "menuitemradio",
    "option",
    "radio",
    "scrollbar",
    "searchbox",
    "slider",
    "spinbutton",
    "switch",
    "tab",
    "textbox",
];

const PLAIN: [&str; 9] = [
    "generic",
    "none",
    "presentation",
    "GenericContainer",
    "InlineTextBox",
    "LayoutTable",
    "LayoutTableCell",
    "LayoutTableRow",
    "LineBreak",
];

#[derive(Debug, Default)]
pub(crate) struct Elements {
    numbers: HashMap<(String, i64), usize>,
    known: HashMap<usize, Element>,
    last: usize,
    owners: HashMap<String, Element>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Element {
    pub(crate) session: String,
    pub(crate) node: i64,
}

impl Elements {
    fn number(&mut self, element: Element) -> usize {
        let key = (element.session.clone(), element.node);
        *self.numbers.entry(key).or_insert_with(|| {
            self.last += 1;
            self.known.insert(self.last, element);
            self.last
        })
    }

    pub(crate) fn get(&self, reference: &str) -> Told<Element> {
        reference
            .strip_prefix('e')
            .and_then(|number| number.parse::<usize>().ok())
            .and_then(|number| self.known.get(&number))
            .cloned()
            .ok_or_else(|| format!("no element is called {reference}; look at the page again"))
    }

    pub(crate) fn forget(&mut self, session: &str) {
        self.known.retain(|_, element| element.session != session);
        self.numbers.retain(|(kept, _), _| kept != session);
        self.owners
            .retain(|frame, element| frame != session && element.session != session);
    }

    pub(crate) fn owner(&self, session: &str) -> Option<Element> {
        self.owners.get(session).cloned()
    }
}

pub(crate) async fn read(tab: &Arc<Tab>, within: Option<&Element>) -> Told<Vec<String>> {
    let root = tab.devtools().await?.session().to_owned();
    let mut reading = Reading {
        tab,
        lines: Vec::new(),
        length: 0,
    };
    let (session, node) = match within {
        Some(element) => (element.session.clone(), Some(element.node)),
        None => (root, None),
    };
    reading.frame(session, None, node, 0).await?;
    if reading.is_full() {
        reading
            .lines
            .push("(cut here; look `within` an element for the rest)".to_owned());
    }
    Ok(reading.lines)
}

struct Reading<'t> {
    tab: &'t Arc<Tab>,
    lines: Vec<String>,
    length: usize,
}

struct Tree {
    session: String,
    nodes: HashMap<String, Value>,
}

type Walked<'w> = Pin<Box<dyn Future<Output = Told<()>> + Send + 'w>>;

impl Reading<'_> {
    fn is_full(&self) -> bool {
        self.length >= LONGEST
    }

    fn line(&mut self, depth: usize, line: &str) {
        self.length += line.len() + depth * 2 + 1;
        self.lines.push(format!("{}- {line}", "  ".repeat(depth)));
    }

    fn frame(
        &mut self,
        session: String,
        frame: Option<String>,
        within: Option<i64>,
        depth: usize,
    ) -> Walked<'_> {
        Box::pin(async move {
            let params = match &frame {
                Some(frame) => json!({ "frameId": frame }),
                None => json!({}),
            };
            let mut answer = self
                .tab
                .call_in(&session, "Accessibility.getFullAXTree", params)
                .await?;
            let Value::Array(listed) = answer["nodes"].take() else {
                return Ok(());
            };
            let start = match within {
                Some(node) => listed
                    .iter()
                    .find(|listed| listed["backendDOMNodeId"] == node),
                None => listed.first(),
            }
            .and_then(|node| node["nodeId"].as_str())
            .map(str::to_owned);
            let nodes = listed
                .into_iter()
                .filter_map(|node| Some((node["nodeId"].as_str()?.to_owned(), node)))
                .collect();
            let tree = Tree { session, nodes };
            match start {
                Some(start) => self.walk(&tree, &start, "", depth).await,
                None => Err("the element left the page; look again".to_owned()),
            }
        })
    }

    fn walk<'w>(
        &'w mut self,
        tree: &'w Tree,
        id: &'w str,
        above: &'w str,
        depth: usize,
    ) -> Walked<'w> {
        Box::pin(async move {
            let Some(node) = tree.nodes.get(id).filter(|_| !self.is_full()) else {
                return Ok(());
            };
            let role = node["role"]["value"].as_str().unwrap_or_default();
            if role == "InlineTextBox" {
                return Ok(());
            }
            let name = squeezed(node["name"]["value"].as_str().unwrap_or_default());
            let backend = node["backendDOMNodeId"].as_i64();
            let hidden = node["ignored"] == true;
            let plain =
                hidden || (PLAIN.contains(&role) && name.is_empty()) || role == "RootWebArea";
            let mut within = above.to_owned();
            let mut inner = depth;
            if role == "StaticText" {
                if !hidden && !name.is_empty() && !above.contains(name.as_str()) {
                    self.line(depth, &format!("text: {}", cut(&name, LONGEST_NAME)));
                }
                return Ok(());
            }
            if !plain {
                let line = self.described(tree, node, role, &name, backend);
                self.line(depth, &line);
                within = name;
                inner += 1;
            }
            if role == "Iframe"
                && !hidden
                && let Some(backend) = backend
            {
                return self.enter(tree, backend, inner).await;
            }
            for child in node["childIds"].as_array().into_iter().flatten() {
                if let Some(child) = child.as_str() {
                    self.walk(tree, child, &within, inner).await?;
                }
            }
            Ok(())
        })
    }

    async fn enter(&mut self, tree: &Tree, iframe: i64, depth: usize) -> Told<()> {
        let described = self
            .tab
            .call_in(
                &tree.session,
                "DOM.describeNode",
                json!({ "backendNodeId": iframe }),
            )
            .await?;
        let Some(frame) = described["node"]["frameId"].as_str() else {
            return Ok(());
        };
        let entered = match self.tab.frame_session(frame) {
            Some(session) => {
                self.tab.elements.lock().owners.insert(
                    session.clone(),
                    Element {
                        session: tree.session.clone(),
                        node: iframe,
                    },
                );
                self.frame(session, None, None, depth).await
            }
            None => {
                self.frame(tree.session.clone(), Some(frame.to_owned()), None, depth)
                    .await
            }
        };
        if let Err(error) = entered {
            tracing::debug!(error, "a frame could not be read");
            self.line(depth, "(this frame could not be read)");
        }
        Ok(())
    }

    fn described(
        &self,
        tree: &Tree,
        node: &Value,
        role: &str,
        name: &str,
        backend: Option<i64>,
    ) -> String {
        let property = |wanted: &str| {
            node["properties"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|property| property["name"] == wanted)
                .map(|property| &property["value"]["value"])
        };
        let mut line = role.to_owned();
        if !name.is_empty() {
            line.push_str(&format!(" \"{}\"", cut(name, LONGEST_NAME)));
        }
        let workable = WORKABLE.contains(&role)
            || property("focusable").is_some_and(|focusable| *focusable == true)
            || property("editable").is_some();
        if let Some(node) = backend.filter(|_| workable) {
            let number = self.tab.elements.lock().number(Element {
                session: tree.session.clone(),
                node,
            });
            line.push_str(&format!(" [e{number}]"));
        }
        let mut states = Vec::new();
        match &node["value"]["value"] {
            Value::String(value) if !value.is_empty() && value != name => {
                states.push(format!("value \"{}\"", cut(&squeezed(value), LONGEST_NAME)));
            }
            Value::Number(value) => states.push(format!("value {value}")),
            _ => {}
        }
        for state in [
            "checked", "pressed", "selected", "expanded", "disabled", "required", "focused",
        ] {
            match property(state) {
                Some(Value::Bool(true)) => states.push(state.to_owned()),
                Some(Value::Bool(false)) if state == "expanded" => {
                    states.push("collapsed".to_owned());
                }
                Some(Value::String(value)) if value == "true" => states.push(state.to_owned()),
                Some(Value::String(value)) if value == "mixed" => {
                    states.push(format!("{state} partly"));
                }
                _ => {}
            }
        }
        if !states.is_empty() {
            line.push_str(&format!(" ({})", states.join(", ")));
        }
        if role == "link"
            && let Some(url) = property("url").and_then(Value::as_str)
        {
            line.push_str(&format!(" -> {}", cut(url, LONGEST_LINK)));
        }
        line
    }
}

fn squeezed(text: &str) -> String {
    text.split_whitespace().collect::<Vec<&str>>().join(" ")
}

fn cut(text: &str, longest: usize) -> String {
    match text.char_indices().nth(longest) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_owned(),
    }
}
