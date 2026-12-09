use std::future::Future;

use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value, json};

use crate::actor::ActorId;
use crate::client::Client;
use crate::error::{Error, Result};
use crate::front::{Front, LongString};

pub const ELEMENT_NODE: u16 = 1;
pub const TEXT_NODE: u16 = 3;
pub const CDATA_SECTION_NODE: u16 = 4;
pub const PROCESSING_INSTRUCTION_NODE: u16 = 7;
pub const COMMENT_NODE: u16 = 8;
pub const DOCUMENT_NODE: u16 = 9;
pub const DOCUMENT_TYPE_NODE: u16 = 10;
pub const DOCUMENT_FRAGMENT_NODE: u16 = 11;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Attribute {
    pub name: String,
    #[serde(default)]
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeForm {
    pub actor: ActorId,
    #[serde(default)]
    pub parent: Option<ActorId>,
    #[serde(default)]
    pub host: Option<ActorId>,
    #[serde(default, rename = "baseURI")]
    pub base_uri: Option<String>,
    pub node_type: u16,
    #[serde(default, rename = "namespaceURI")]
    pub namespace_uri: Option<String>,
    #[serde(default)]
    pub node_name: String,
    #[serde(default)]
    pub node_value: Option<String>,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub num_children: u32,
    #[serde(default)]
    pub inline_text_child: Option<Box<NodeForm>>,
    #[serde(default)]
    pub display_type: Option<String>,
    #[serde(default, deserialize_with = "flag")]
    pub is_scrollable: bool,
    #[serde(default, deserialize_with = "flag")]
    pub is_top_level_document: bool,
    #[serde(default, deserialize_with = "flag")]
    pub causes_overflow: bool,
    #[serde(default)]
    pub container_type: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub public_id: Option<String>,
    #[serde(default)]
    pub system_id: Option<String>,
    #[serde(default)]
    pub attrs: Vec<Attribute>,
    #[serde(default)]
    pub custom_element_location: Option<Value>,
    #[serde(default, deserialize_with = "flag")]
    pub is_pseudo_element: bool,
    #[serde(default, deserialize_with = "flag")]
    pub is_native_anonymous: bool,
    #[serde(default, deserialize_with = "flag")]
    pub is_shadow_root: bool,
    #[serde(default)]
    pub shadow_root_mode: Option<String>,
    #[serde(default, deserialize_with = "flag")]
    pub is_shadow_host: bool,
    #[serde(default, deserialize_with = "flag")]
    pub is_direct_shadow_host_child: bool,
    #[serde(default)]
    pub pseudo_class_locks: Vec<String>,
    #[serde(default = "displayed")]
    pub is_displayed: bool,
    #[serde(default, deserialize_with = "flag")]
    pub is_in_html_document: bool,
    #[serde(default, deserialize_with = "flag")]
    pub has_event_listeners: bool,
    #[serde(default, deserialize_with = "flag")]
    pub is_document_element: bool,
    #[serde(default, deserialize_with = "flag")]
    pub use_child_target_to_fetch_children: bool,
    #[serde(default, rename = "browsingContextID")]
    pub browsing_context_id: Option<u64>,
}

fn displayed() -> bool {
    true
}

fn flag<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    Ok(Option::<bool>::deserialize(deserializer)?.unwrap_or(false))
}

impl NodeForm {
    #[must_use]
    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|attribute| attribute.name == name)
            .map(|attribute| attribute.value.as_str())
    }

    #[must_use]
    pub fn is_element(&self) -> bool {
        self.node_type == ELEMENT_NODE
    }

    #[must_use]
    pub fn tag(&self) -> String {
        match self.is_in_html_document {
            true => self.node_name.to_lowercase(),
            false => self.node_name.clone(),
        }
    }

    #[must_use]
    pub fn selector_label(&self) -> String {
        let mut label = match self.is_pseudo_element {
            true => self.display_name.clone(),
            false => self.tag(),
        };
        if let Some(id) = self.attribute("id").filter(|id| !id.is_empty()) {
            label.push('#');
            label.push_str(id);
        }
        if let Some(classes) = self.attribute("class") {
            for class in classes.split_whitespace() {
                label.push('.');
                label.push_str(class);
            }
        }
        label
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisconnectedNode {
    pub node: NodeForm,
    #[serde(default)]
    pub new_parents: Vec<NodeForm>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Children {
    pub nodes: Vec<NodeForm>,
    #[serde(default)]
    pub has_first: bool,
    #[serde(default)]
    pub has_last: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Mutation {
    Attribute {
        target: ActorId,
        name: String,
        value: Option<String>,
    },
    CharacterData {
        target: ActorId,
        value: String,
    },
    ChildList {
        target: ActorId,
        num_children: u32,
        added: Vec<ActorId>,
        removed: Vec<ActorId>,
        inline_text_child: Option<NodeForm>,
    },
    InlineTextChild {
        target: ActorId,
        child: Option<NodeForm>,
    },
    Events {
        target: ActorId,
        has_listeners: bool,
    },
    PseudoClassLock {
        target: ActorId,
        locks: Vec<String>,
    },
    Unretained {
        target: ActorId,
    },
    Reloaded {
        target: ActorId,
    },
    Other {
        target: ActorId,
    },
}

impl Mutation {
    fn from_value(value: &Value) -> Option<Mutation> {
        let target = ActorId::from(value.get("target")?.as_str()?);
        let text = |name: &str| value.get(name).and_then(Value::as_str).map(str::to_owned);
        let actors = |name: &str| -> Vec<ActorId> {
            value
                .get(name)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|actor| actor.as_str().map(ActorId::from))
                .collect()
        };
        let form = |name: &str| {
            value
                .get(name)
                .filter(|form| !form.is_null())
                .and_then(|form| serde_json::from_value::<NodeForm>(form.clone()).ok())
        };
        Some(match value.get("type")?.as_str()? {
            "attributes" => Mutation::Attribute {
                target,
                name: text("attributeName").unwrap_or_default(),
                value: text("newValue"),
            },
            "characterData" => Mutation::CharacterData {
                target,
                value: text("newValue").unwrap_or_default(),
            },
            "childList" | "nativeAnonymousChildList" => Mutation::ChildList {
                target,
                num_children: value
                    .get("numChildren")
                    .and_then(Value::as_u64)
                    .unwrap_or_default() as u32,
                added: actors("added"),
                removed: actors("removed"),
                inline_text_child: form("inlineTextChild"),
            },
            "inlineTextChild" => Mutation::InlineTextChild {
                target,
                child: form("inlineTextChild"),
            },
            "events" => Mutation::Events {
                target,
                has_listeners: value
                    .get("hasEventListeners")
                    .and_then(Value::as_bool)
                    .unwrap_or_default(),
            },
            "pseudoClassLock" => Mutation::PseudoClassLock {
                target,
                locks: value
                    .get("pseudoClassLocks")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|lock| lock.as_str().map(str::to_owned))
                    .collect(),
            },
            "unretained" => Mutation::Unretained { target },
            "documentUnload" | "frameLoad" | "shadowRootAttached" | "customElementDefined" => {
                Mutation::Reloaded { target }
            }
            _ => Mutation::Other { target },
        })
    }

    #[must_use]
    pub fn target(&self) -> &ActorId {
        match self {
            Mutation::Attribute { target, .. }
            | Mutation::CharacterData { target, .. }
            | Mutation::ChildList { target, .. }
            | Mutation::InlineTextChild { target, .. }
            | Mutation::Events { target, .. }
            | Mutation::PseudoClassLock { target, .. }
            | Mutation::Unretained { target }
            | Mutation::Reloaded { target }
            | Mutation::Other { target } => target,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdjacentPosition {
    BeforeBegin,
    AfterBegin,
    BeforeEnd,
    AfterEnd,
}

impl AdjacentPosition {
    const fn name(self) -> &'static str {
        match self {
            AdjacentPosition::BeforeBegin => "beforeBegin",
            AdjacentPosition::AfterBegin => "afterBegin",
            AdjacentPosition::BeforeEnd => "beforeEnd",
            AdjacentPosition::AfterEnd => "afterEnd",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Inspector(Front);

impl Inspector {
    #[must_use]
    pub fn new(client: &Client, actor: ActorId) -> Inspector {
        Inspector(Front::new(client, actor))
    }

    pub fn walker(
        &self,
    ) -> impl Future<Output = Result<(Walker, NodeForm)>> + Send + 'static + use<> {
        let reply = self.0.field::<Value>(
            "getWalker",
            json!({ "options": { "showAllAnonymousContent": false } }),
            "walker",
        );
        let client = self.0.client().clone();
        let owner = self.0.actor().clone();
        async move {
            let form = reply.await?;
            let actor = form
                .get("actor")
                .and_then(Value::as_str)
                .ok_or_else(|| Error::malformed(&owner, "walker without an actor"))?;
            let root = serde_json::from_value::<NodeForm>(
                form.get("root").cloned().unwrap_or(Value::Null),
            )
            .map_err(|error| Error::malformed(&owner, error))?;
            Ok((Walker(Front::new(&client, ActorId::from(actor))), root))
        }
    }

    pub fn page_style(&self) -> impl Future<Output = Result<PageStyle>> + Send + 'static + use<> {
        let reply = self
            .0
            .field::<Value>("getPageStyle", json!({}), "pageStyle");
        let client = self.0.client().clone();
        let owner = self.0.actor().clone();
        async move {
            let form = reply.await?;
            let actor = form
                .get("actor")
                .and_then(Value::as_str)
                .ok_or_else(|| Error::malformed(&owner, "page style without an actor"))?;
            Ok(PageStyle(Front::new(&client, ActorId::from(actor))))
        }
    }

    pub fn highlighter(
        &self,
        kind: HighlighterKind,
    ) -> impl Future<Output = Result<Option<Highlighter>>> + Send + 'static + use<> {
        let reply = self.0.field::<Option<Value>>(
            "getHighlighterByType",
            json!({ "typeName": kind.name(), "forceNew": false }),
            "highlighter",
        );
        let client = self.0.client().clone();
        async move {
            Ok(reply.await?.and_then(|form| {
                let actor = form.get("actor")?.as_str()?;
                Some(Highlighter(Front::new(&client, ActorId::from(actor))))
            }))
        }
    }

    pub fn pick_color(
        &self,
        copy_on_select: bool,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done(
            "pickColorFromPage",
            json!({ "options": { "copyOnSelect": copy_on_select, "fromMenu": false } }),
        )
    }

    pub fn cancel_pick_color(&self) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done("cancelPickColorFromPage", json!({}))
    }

    pub fn resolve_url(
        &self,
        url: &str,
        node: Option<&ActorId>,
    ) -> impl Future<Output = Result<String>> + Send + 'static + use<> {
        self.0.field(
            "resolveRelativeURL",
            json!({ "url": url, "node": node }),
            "value",
        )
    }

    pub fn image_data(
        &self,
        url: &str,
        max_dimension: Option<u32>,
    ) -> impl Future<Output = Result<ImageData>> + Send + 'static + use<> {
        self.0.call(
            "getImageDataFromURL",
            json!({ "url": url, "maxDim": max_dimension }),
        )
    }

    #[must_use]
    pub fn actor(&self) -> &ActorId {
        self.0.actor()
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ImageData {
    pub data: LongString,
    #[serde(default)]
    pub size: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Walker(Front);

impl Walker {
    #[must_use]
    pub fn actor(&self) -> &ActorId {
        self.0.actor()
    }

    #[must_use]
    pub fn client(&self) -> &Client {
        self.0.client()
    }

    pub fn children(
        &self,
        node: &ActorId,
        max_nodes: u32,
        center: Option<&ActorId>,
    ) -> impl Future<Output = Result<Children>> + Send + 'static + use<> {
        let mut args = json!({ "node": node, "maxNodes": max_nodes });
        if let Some(center) = center {
            args["center"] = json!(center);
        }
        self.0.call("children", args)
    }

    pub fn children_from(
        &self,
        node: &ActorId,
        max_nodes: u32,
        start: &ActorId,
    ) -> impl Future<Output = Result<Children>> + Send + 'static + use<> {
        self.0.call(
            "children",
            json!({ "node": node, "maxNodes": max_nodes, "start": start }),
        )
    }

    pub fn document_element(
        &self,
    ) -> impl Future<Output = Result<Option<NodeForm>>> + Send + 'static + use<> {
        self.0
            .field("documentElement", json!({ "node": null }), "node")
    }

    pub fn query_selector(
        &self,
        node: &ActorId,
        selector: &str,
    ) -> impl Future<Output = Result<Option<DisconnectedNode>>> + Send + 'static + use<> {
        let reply = self.0.call::<Value>(
            "querySelector",
            json!({ "node": node, "selector": selector }),
        );
        let owner = self.0.actor().clone();
        async move { disconnected(&owner, reply.await?) }
    }

    pub fn search(
        &self,
        query: &str,
    ) -> impl Future<Output = Result<NodeList>> + Send + 'static + use<> {
        let reply = self
            .0
            .field::<Value>("search", json!({ "query": query }), "list");
        let client = self.0.client().clone();
        let owner = self.0.actor().clone();
        async move {
            let result = reply.await?;
            let list = result
                .get("list")
                .ok_or_else(|| Error::malformed(&owner, "search without a list"))?;
            NodeList::from_form(&client, list)
                .ok_or_else(|| Error::malformed(&owner, "malformed node list"))
        }
    }

    pub fn suggestions(
        &self,
        query: &str,
        completing: &str,
        state: &str,
    ) -> impl Future<Output = Result<Vec<Vec<String>>>> + Send + 'static + use<> {
        self.0.field(
            "getSuggestionsForQuery",
            json!({ "query": query, "completing": completing, "selectorState": state }),
            "list",
        )
    }

    pub fn mutations(
        &self,
    ) -> impl Future<Output = Result<Vec<Mutation>>> + Send + 'static + use<> {
        let reply =
            self.0
                .field::<Vec<Value>>("getMutations", json!({ "cleanup": true }), "mutations");
        async move {
            Ok(reply
                .await?
                .iter()
                .filter_map(Mutation::from_value)
                .collect())
        }
    }

    pub fn watch_root_node(&self) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done("watchRootNode", json!({}))
    }

    pub fn add_pseudo_class_lock(
        &self,
        node: &ActorId,
        pseudo_class: &str,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done(
            "addPseudoClassLock",
            json!({ "node": node, "pseudoClass": pseudo_class, "parents": true, "enabled": true }),
        )
    }

    pub fn remove_pseudo_class_lock(
        &self,
        node: &ActorId,
        pseudo_class: &str,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done(
            "removePseudoClassLock",
            json!({ "node": node, "pseudoClass": pseudo_class, "parents": true }),
        )
    }

    pub fn clear_pseudo_class_locks(
        &self,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0
            .done("clearPseudoClassLocks", json!({ "node": null }))
    }

    pub fn inner_html(
        &self,
        node: &ActorId,
    ) -> impl Future<Output = Result<String>> + Send + 'static + use<> {
        self.long_text("innerHTML", node)
    }

    pub fn outer_html(
        &self,
        node: &ActorId,
    ) -> impl Future<Output = Result<String>> + Send + 'static + use<> {
        self.long_text("outerHTML", node)
    }

    fn long_text(
        &self,
        kind: &str,
        node: &ActorId,
    ) -> impl Future<Output = Result<String>> + Send + 'static + use<> {
        let reply = self
            .0
            .field::<LongString>(kind, json!({ "node": node }), "value");
        let client = self.0.client().clone();
        async move { reply.await?.fetch(&client).await }
    }

    pub fn set_outer_html(
        &self,
        node: &ActorId,
        html: &str,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0
            .done("setOuterHTML", json!({ "node": node, "value": html }))
    }

    pub fn insert_adjacent_html(
        &self,
        node: &ActorId,
        position: AdjacentPosition,
        html: &str,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done(
            "insertAdjacentHTML",
            json!({ "node": node, "position": position.name(), "value": html }),
        )
    }

    pub fn remove_node(
        &self,
        node: &ActorId,
    ) -> impl Future<Output = Result<Option<NodeForm>>> + Send + 'static + use<> {
        self.0
            .field("removeNode", json!({ "node": node }), "nextSibling")
    }

    pub fn insert_before(
        &self,
        node: &ActorId,
        parent: &ActorId,
        sibling: Option<&ActorId>,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done(
            "insertBefore",
            json!({ "node": node, "parent": parent, "sibling": sibling }),
        )
    }

    pub fn duplicate_node(
        &self,
        node: &ActorId,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done("duplicateNode", json!({ "node": node }))
    }

    pub fn edit_tag_name(
        &self,
        node: &ActorId,
        tag: &str,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0
            .done("editTagName", json!({ "node": node, "tagName": tag }))
    }

    pub fn hide_node(&self, node: &ActorId) {
        self.0.tell("hideNode", json!({ "node": node }));
    }

    pub fn unhide_node(&self, node: &ActorId) {
        self.0.tell("unhideNode", json!({ "node": node }));
    }

    pub fn node_from_reference(
        &self,
        reference: Value,
    ) -> impl Future<Output = Result<Option<DisconnectedNode>>> + Send + 'static + use<> {
        let reply = self.0.field::<Value>(
            "getNodeActorFromContentDomReference",
            json!({ "contentDomReference": reference }),
            "nodeFront",
        );
        let owner = self.0.actor().clone();
        async move { disconnected(&owner, reply.await?) }
    }

    pub fn node_from_actor(
        &self,
        actor: &ActorId,
        path: &[&str],
    ) -> impl Future<Output = Result<Option<DisconnectedNode>>> + Send + 'static + use<> {
        let reply = self.0.field::<Value>(
            "getNodeFromActor",
            json!({ "actorID": actor, "path": path }),
            "node",
        );
        let owner = self.0.actor().clone();
        async move { disconnected(&owner, reply.await?) }
    }

    pub fn style_sheet_owner(
        &self,
        style_sheet: &str,
    ) -> impl Future<Output = Result<Option<DisconnectedNode>>> + Send + 'static + use<> {
        let reply = self.0.field::<Value>(
            "getStyleSheetOwnerNode",
            json!({ "styleSheetActorID": style_sheet }),
            "ownerNode",
        );
        let owner = self.0.actor().clone();
        async move { disconnected(&owner, reply.await?) }
    }

    pub fn pick(&self) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0
            .done("pick", json!({ "doFocus": true, "isLocalTab": true }))
    }

    pub fn cancel_pick(&self) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done("cancelPick", json!({}))
    }

    pub fn set_mutation_breakpoints(
        &self,
        node: &ActorId,
        breakpoints: MutationBreakpoints,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done(
            "setMutationBreakpoints",
            json!({
                "node": node,
                "subtree": breakpoints.subtree,
                "removal": breakpoints.removal,
                "attribute": breakpoints.attribute,
            }),
        )
    }

    pub fn layout(&self) -> impl Future<Output = Result<Layout>> + Send + 'static + use<> {
        let reply = self
            .0
            .field::<Value>("getLayoutInspector", json!({}), "actor");
        let client = self.0.client().clone();
        let owner = self.0.actor().clone();
        async move {
            let form = reply.await?;
            let actor = form
                .get("actor")
                .and_then(Value::as_str)
                .ok_or_else(|| Error::malformed(&owner, "layout without an actor"))?;
            Ok(Layout(Front::new(&client, ActorId::from(actor))))
        }
    }

    pub fn release_node(&self, node: &ActorId) {
        self.0
            .tell("releaseNode", json!({ "node": node, "force": true }));
    }

    #[must_use]
    pub fn node(&self, node: &ActorId) -> Node {
        Node(Front::new(self.0.client(), node.clone()))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MutationBreakpoints {
    pub subtree: bool,
    pub removal: bool,
    pub attribute: bool,
}

fn disconnected(owner: &ActorId, value: Value) -> Result<Option<DisconnectedNode>> {
    if value.get("node").is_none_or(Value::is_null) {
        return Ok(None);
    }
    serde_json::from_value(value)
        .map(Some)
        .map_err(|error| Error::malformed(owner, error))
}

#[derive(Clone, Debug, PartialEq)]
pub struct NodeList {
    front: Front,
    pub length: u32,
}

impl NodeList {
    fn from_form(client: &Client, form: &Value) -> Option<NodeList> {
        Some(NodeList {
            front: Front::new(client, ActorId::from(form.get("actor")?.as_str()?)),
            length: form
                .get("length")
                .and_then(Value::as_u64)
                .unwrap_or_default() as u32,
        })
    }

    pub fn items(
        &self,
        start: u32,
        end: u32,
    ) -> impl Future<Output = Result<Vec<DisconnectedNode>>> + Send + 'static + use<> {
        let reply = self
            .front
            .call::<Value>("items", json!({ "start": start, "end": end }));
        async move {
            let reply = reply.await?;
            let parents: Vec<NodeForm> = reply
                .get("newParents")
                .and_then(|parents| serde_json::from_value(parents.clone()).ok())
                .unwrap_or_default();
            let nodes: Vec<NodeForm> = reply
                .get("nodes")
                .and_then(|nodes| serde_json::from_value(nodes.clone()).ok())
                .unwrap_or_default();
            let mut parents = Some(parents);
            Ok(nodes
                .into_iter()
                .map(|node| DisconnectedNode {
                    node,
                    new_parents: parents.take().unwrap_or_default(),
                })
                .collect())
        }
    }

    pub fn release(&self) {
        self.front.release();
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventListenerInfo {
    #[serde(default)]
    pub event_listener_info_id: Option<String>,
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub handler: String,
    #[serde(default)]
    pub origin: String,
    #[serde(default)]
    pub tags: String,
    #[serde(default)]
    pub capturing: bool,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub hide: Value,
    #[serde(default)]
    pub native: bool,
    #[serde(default)]
    pub source_actor: Option<ActorId>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node(Front);

impl Node {
    #[must_use]
    pub fn actor(&self) -> &ActorId {
        self.0.actor()
    }

    pub fn modify_attributes(
        &self,
        modifications: Vec<AttributeChange>,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        let modifications: Vec<Value> = modifications
            .into_iter()
            .map(|change| match change.value {
                Some(value) => json!({ "attributeName": change.name, "newValue": value }),
                None => json!({ "attributeName": change.name }),
            })
            .collect();
        self.0.done(
            "modifyAttributes",
            json!({ "modifications": modifications }),
        )
    }

    pub fn value(&self) -> impl Future<Output = Result<String>> + Send + 'static + use<> {
        let reply = self
            .0
            .field::<LongString>("getNodeValue", json!({}), "value");
        let client = self.0.client().clone();
        async move { reply.await?.fetch(&client).await }
    }

    pub fn set_value(
        &self,
        value: &str,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done("setNodeValue", json!({ "value": value }))
    }

    pub fn unique_selector(&self) -> impl Future<Output = Result<String>> + Send + 'static + use<> {
        self.0.field("getUniqueSelector", json!({}), "value")
    }

    pub fn css_path(&self) -> impl Future<Output = Result<String>> + Send + 'static + use<> {
        self.0.field("getCssPath", json!({}), "value")
    }

    pub fn xpath(&self) -> impl Future<Output = Result<String>> + Send + 'static + use<> {
        self.0.field("getXPath", json!({}), "value")
    }

    pub fn scroll_into_view(&self) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done("scrollIntoView", json!({}))
    }

    pub fn event_listeners(
        &self,
    ) -> impl Future<Output = Result<Vec<EventListenerInfo>>> + Send + 'static + use<> {
        self.0.field("getEventListenerInfo", json!({}), "events")
    }

    pub fn set_event_listener_enabled(
        &self,
        id: &str,
        enabled: bool,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        let kind = match enabled {
            true => "enableEventListener",
            false => "disableEventListener",
        };
        self.0.done(kind, json!({ "eventListenerInfoId": id }))
    }

    pub fn image_data(
        &self,
        max_dimension: Option<u32>,
    ) -> impl Future<Output = Result<ImageData>> + Send + 'static + use<> {
        self.0
            .call("getImageData", json!({ "maxDim": max_dimension }))
    }

    pub fn background_color(&self) -> impl Future<Output = Result<Value>> + Send + 'static + use<> {
        self.0.call("getBackgroundColor", json!({}))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttributeChange {
    pub name: String,
    pub value: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HighlighterKind {
    BoxModel,
    CssGrid,
    Flexbox,
    Rulers,
    MeasuringTool,
    GeometryEditor,
    Shapes,
    Selector,
    Tabbing,
    Viewport,
    PausedDebugger,
}

impl HighlighterKind {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            HighlighterKind::BoxModel => "BoxModelHighlighter",
            HighlighterKind::CssGrid => "CssGridHighlighter",
            HighlighterKind::Flexbox => "FlexboxHighlighter",
            HighlighterKind::Rulers => "RulersHighlighter",
            HighlighterKind::MeasuringTool => "MeasuringToolHighlighter",
            HighlighterKind::GeometryEditor => "GeometryEditorHighlighter",
            HighlighterKind::Shapes => "ShapesHighlighter",
            HighlighterKind::Selector => "SelectorHighlighter",
            HighlighterKind::Tabbing => "TabbingOrderHighlighter",
            HighlighterKind::Viewport => "ViewportSizeOnResizeHighlighter",
            HighlighterKind::PausedDebugger => "PausedDebuggerOverlay",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Highlighter(Front);

impl Highlighter {
    pub fn show(
        &self,
        node: Option<&ActorId>,
        options: Value,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0
            .done("show", json!({ "node": node, "options": options }))
    }

    pub fn hide(&self) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done("hide", json!({}))
    }

    pub fn finalize(&self) {
        self.0.tell("finalize", json!({}));
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleTraits {
    #[serde(default)]
    pub can_set_rule_text: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Declaration {
    pub name: String,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub priority: String,
    #[serde(default)]
    pub terminator: String,
    #[serde(default)]
    pub offsets: Option<[usize; 2]>,
    #[serde(default)]
    pub colon_offsets: Option<[usize; 2]>,
    #[serde(default)]
    pub comment_offsets: Option<[usize; 2]>,
    #[serde(default = "valid")]
    pub is_valid: bool,
    #[serde(default = "valid")]
    pub is_name_valid: bool,
    #[serde(default)]
    pub is_custom_property: bool,
    #[serde(default)]
    pub inactive_css_data: Option<Value>,
    #[serde(default)]
    pub computed_value: Option<String>,
    #[serde(default)]
    pub invalid_at_computed_value_time: bool,
    #[serde(default)]
    pub syntax: Option<String>,
}

fn valid() -> bool {
    true
}

impl Declaration {
    #[must_use]
    pub fn is_enabled(&self) -> bool {
        self.comment_offsets.is_none()
    }

    #[must_use]
    pub fn is_important(&self) -> bool {
        self.priority == "important"
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleForm {
    pub actor: ActorId,
    #[serde(rename = "type", default)]
    pub rule_type: u32,
    #[serde(default)]
    pub class_name: String,
    #[serde(default)]
    pub line: Option<u32>,
    #[serde(default)]
    pub column: Option<u32>,
    #[serde(default = "rule_traits")]
    pub traits: RuleTraits,
    #[serde(default)]
    pub ancestor_data: Vec<Value>,
    #[serde(default)]
    pub parent_style_sheet: Option<String>,
    #[serde(default)]
    pub authored_text: Option<String>,
    #[serde(default)]
    pub css_text: Option<String>,
    #[serde(default)]
    pub selectors: Vec<String>,
    #[serde(default)]
    pub selectors_specificity: Vec<u32>,
    #[serde(default)]
    pub selector_warnings: Vec<Value>,
    #[serde(default)]
    pub href: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub key_text: Option<String>,
    #[serde(default)]
    pub user_added: bool,
    #[serde(default)]
    pub declarations: Vec<Declaration>,
}

fn rule_traits() -> RuleTraits {
    RuleTraits {
        can_set_rule_text: false,
    }
}

impl RuleForm {
    #[must_use]
    pub fn is_element_style(&self) -> bool {
        self.rule_type == 100
    }

    #[must_use]
    pub fn text(&self) -> &str {
        self.authored_text
            .as_deref()
            .or(self.css_text.as_deref())
            .unwrap_or_default()
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppliedStyle {
    pub rule: RuleForm,
    #[serde(default)]
    pub pseudo_element: Option<String>,
    #[serde(default)]
    pub is_system: bool,
    #[serde(default)]
    pub inherited: Option<ActorId>,
    #[serde(default)]
    pub dark_color_scheme: Option<bool>,
    #[serde(default)]
    pub matched_selector_indexes: Option<Vec<usize>>,
    #[serde(default)]
    pub keyframes: Option<RuleForm>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ComputedValue {
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub priority: String,
    #[serde(default)]
    pub matched: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct MatchedSelector {
    pub rule: ActorId,
    #[serde(default)]
    pub selector: String,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub status: u32,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct MatchedSelectors {
    #[serde(default)]
    pub rules: Vec<RuleForm>,
    #[serde(default)]
    pub matched: Vec<MatchedSelector>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FontFace {
    #[serde(default)]
    pub name: String,
    #[serde(default, rename = "CSSFamilyName")]
    pub css_family_name: String,
    #[serde(default)]
    pub rule: Option<RuleForm>,
    #[serde(default, rename = "URI")]
    pub uri: String,
    #[serde(default)]
    pub format: String,
    #[serde(default)]
    pub preview: Option<FontPreview>,
    #[serde(default)]
    pub local_name: String,
    #[serde(default)]
    pub metadata: String,
    #[serde(default)]
    pub variation_axes: Vec<FontAxis>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct FontPreview {
    pub data: Option<LongString>,
    #[serde(default)]
    pub size: Value,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FontAxis {
    pub tag: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub min_value: f64,
    #[serde(default)]
    pub max_value: f64,
    #[serde(default)]
    pub default_value: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StyleFilter {
    User,
    UserAgent,
}

impl StyleFilter {
    const fn name(self) -> &'static str {
        match self {
            StyleFilter::User => "user",
            StyleFilter::UserAgent => "ua",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum PropertyChange {
    Set {
        index: usize,
        name: String,
        value: String,
        important: bool,
    },
    Remove {
        index: usize,
        name: String,
    },
}

impl PropertyChange {
    fn to_value(&self) -> Value {
        match self {
            PropertyChange::Set {
                index,
                name,
                value,
                important,
            } => json!({
                "type": "set",
                "index": index,
                "name": name,
                "value": value,
                "priority": if *important { "important" } else { "" },
            }),
            PropertyChange::Remove { index, name } => {
                json!({ "type": "remove", "index": index, "name": name })
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PageStyle(Front);

impl PageStyle {
    #[must_use]
    pub fn actor(&self) -> &ActorId {
        self.0.actor()
    }

    pub fn applied(
        &self,
        node: &ActorId,
        filter: StyleFilter,
    ) -> impl Future<Output = Result<Vec<AppliedStyle>>> + Send + 'static + use<> {
        self.0.field(
            "getApplied",
            json!({
                "node": node,
                "inherited": true,
                "matchedSelectors": true,
                "skipPseudo": false,
                "filter": filter.name(),
            }),
            "entries",
        )
    }

    pub fn computed(
        &self,
        node: &ActorId,
        filter: StyleFilter,
    ) -> impl Future<Output = Result<Map<String, Value>>> + Send + 'static + use<> {
        self.0.field(
            "getComputed",
            json!({
                "node": node,
                "markMatched": true,
                "onlyMatched": false,
                "filter": filter.name(),
            }),
            "computed",
        )
    }

    pub fn matched_selectors(
        &self,
        node: &ActorId,
        property: &str,
        filter: StyleFilter,
    ) -> impl Future<Output = Result<MatchedSelectors>> + Send + 'static + use<> {
        self.0.call(
            "getMatchedSelectors",
            json!({ "node": node, "property": property, "filter": filter.name() }),
        )
    }

    pub fn layout(
        &self,
        node: &ActorId,
    ) -> impl Future<Output = Result<Map<String, Value>>> + Send + 'static + use<> {
        self.0
            .call("getLayout", json!({ "node": node, "autoMargins": true }))
    }

    pub fn used_fonts(
        &self,
        node: &ActorId,
        preview_color: &str,
    ) -> impl Future<Output = Result<Vec<FontFace>>> + Send + 'static + use<> {
        self.0.field(
            "getUsedFontFaces",
            json!({
                "node": node,
                "includePreviews": true,
                "includeVariations": true,
                "previewFillStyle": preview_color,
            }),
            "fontFaces",
        )
    }

    pub fn all_fonts(
        &self,
        preview_color: &str,
    ) -> impl Future<Output = Result<Vec<FontFace>>> + Send + 'static + use<> {
        self.0.field(
            "getAllUsedFontFaces",
            json!({
                "includePreviews": true,
                "includeVariations": false,
                "previewFillStyle": preview_color,
            }),
            "fontFaces",
        )
    }

    pub fn add_rule(
        &self,
        node: &ActorId,
    ) -> impl Future<Output = Result<Vec<AppliedStyle>>> + Send + 'static + use<> {
        self.0.field(
            "addNewRule",
            json!({ "node": node, "pseudoClasses": null }),
            "entries",
        )
    }

    #[must_use]
    pub fn rule(&self, actor: &ActorId) -> StyleRule {
        StyleRule(Front::new(self.0.client(), actor.clone()))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct StyleRule(Front);

impl StyleRule {
    pub fn set_text(
        &self,
        text: &str,
        changes: &[PropertyChange],
    ) -> impl Future<Output = Result<RuleForm>> + Send + 'static + use<> {
        let changes: Vec<Value> = changes.iter().map(PropertyChange::to_value).collect();
        self.0.field(
            "setRuleText",
            json!({ "newText": text, "modifications": changes }),
            "rule",
        )
    }

    pub fn modify(
        &self,
        changes: &[PropertyChange],
    ) -> impl Future<Output = Result<RuleForm>> + Send + 'static + use<> {
        let changes: Vec<Value> = changes.iter().map(PropertyChange::to_value).collect();
        self.0.field(
            "modifyProperties",
            json!({ "modifications": changes }),
            "rule",
        )
    }

    pub fn modify_selector(
        &self,
        node: &ActorId,
        selector: &str,
    ) -> impl Future<Output = Result<bool>> + Send + 'static + use<> {
        self.0.field(
            "modifySelector",
            json!({ "node": node, "value": selector, "editAuthored": true }),
            "isMatching",
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layout(Front);

#[derive(Clone, Debug, PartialEq)]
pub struct GridForm {
    pub actor: ActorId,
    pub container: Option<ActorId>,
    pub is_subgrid: bool,
    pub writing_mode: String,
    pub direction: String,
}

impl Layout {
    pub fn grids(
        &self,
        root: &ActorId,
    ) -> impl Future<Output = Result<Vec<GridForm>>> + Send + 'static + use<> {
        let reply = self
            .0
            .field::<Vec<Value>>("getGrids", json!({ "rootNode": root }), "grids");
        async move {
            Ok(reply
                .await?
                .iter()
                .filter_map(|grid| {
                    let text = |name: &str| {
                        grid.get(name)
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_owned()
                    };
                    Some(GridForm {
                        actor: ActorId::from(grid.get("actor")?.as_str()?),
                        container: grid
                            .get("containerNodeActorID")
                            .and_then(Value::as_str)
                            .map(ActorId::from),
                        is_subgrid: grid
                            .get("isSubgrid")
                            .and_then(Value::as_bool)
                            .unwrap_or_default(),
                        writing_mode: text("writingMode"),
                        direction: text("direction"),
                    })
                })
                .collect())
        }
    }

    pub fn flexbox(
        &self,
        node: &ActorId,
    ) -> impl Future<Output = Result<Option<Value>>> + Send + 'static + use<> {
        self.0.field(
            "getCurrentFlexbox",
            json!({ "node": node, "onlyLookAtParents": false }),
            "flexbox",
        )
    }

    pub fn flex_items(
        &self,
        flexbox: &ActorId,
    ) -> impl Future<Output = Result<Vec<Value>>> + Send + 'static + use<> {
        Front::new(self.0.client(), flexbox.clone()).field("getFlexItems", json!({}), "flexitems")
    }
}
