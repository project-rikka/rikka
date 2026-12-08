use std::future::Future;

use serde::Deserialize;
use serde_json::{Value, json};

use crate::actor::ActorId;
use crate::client::Client;
use crate::error::{Error, Result};
use crate::front::Front;

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccessibleForm {
    pub actor: ActorId,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub level: Option<u32>,
    #[serde(default)]
    pub child_count: u32,
    #[serde(default)]
    pub checks: Option<Value>,
    #[serde(default)]
    pub use_child_target_to_fetch_children: bool,
}

#[derive(Clone, Debug, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccessibleDetails {
    #[serde(default)]
    pub value: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub keyboard_shortcut: Option<String>,
    #[serde(default)]
    pub dom_node_type: Option<u32>,
    #[serde(default)]
    pub index_in_parent: Option<i64>,
    #[serde(default)]
    pub states: Vec<String>,
    #[serde(default)]
    pub actions: Vec<String>,
    #[serde(default)]
    pub attributes: Value,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Simulation {
    None,
    Achromatopsia,
    Protanopia,
    Deuteranopia,
    Tritanopia,
    ContrastLoss,
}

impl Simulation {
    pub const ALL: [Simulation; 6] = [
        Simulation::None,
        Simulation::Achromatopsia,
        Simulation::Protanopia,
        Simulation::Deuteranopia,
        Simulation::Tritanopia,
        Simulation::ContrastLoss,
    ];

    const fn name(self) -> Option<&'static str> {
        match self {
            Simulation::None => None,
            Simulation::Achromatopsia => Some("ACHROMATOPSIA"),
            Simulation::Protanopia => Some("PROTANOPIA"),
            Simulation::Deuteranopia => Some("DEUTERANOPIA"),
            Simulation::Tritanopia => Some("TRITANOPIA"),
            Simulation::ContrastLoss => Some("CONTRAST_LOSS"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Accessibility(Front);

impl Accessibility {
    #[must_use]
    pub fn new(client: &Client, actor: ActorId) -> Accessibility {
        Accessibility(Front::new(client, actor))
    }

    pub fn bootstrap(&self) -> impl Future<Output = Result<Value>> + Send + 'static + use<> {
        self.0.field("bootstrap", json!({}), "state")
    }

    pub fn walker(
        &self,
    ) -> impl Future<Output = Result<AccessibleWalker>> + Send + 'static + use<> {
        let reply = self.0.field::<Value>("getWalker", json!({}), "walker");
        let client = self.0.client().clone();
        let owner = self.0.actor().clone();
        async move {
            let form = reply.await?;
            let actor = form
                .get("actor")
                .and_then(Value::as_str)
                .ok_or_else(|| Error::malformed(&owner, "walker without an actor"))?;
            Ok(AccessibleWalker(Front::new(&client, ActorId::from(actor))))
        }
    }

    pub fn simulator(
        &self,
    ) -> impl Future<Output = Result<Option<Simulator>>> + Send + 'static + use<> {
        let reply = self
            .0
            .field::<Option<Value>>("getSimulator", json!({}), "simulator");
        let client = self.0.client().clone();
        async move {
            Ok(reply.await?.and_then(|form| {
                Some(Simulator(Front::new(
                    &client,
                    ActorId::from(form.get("actor")?.as_str()?),
                )))
            }))
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ParentAccessibility(Front);

impl ParentAccessibility {
    #[must_use]
    pub fn new(client: &Client, actor: ActorId) -> ParentAccessibility {
        ParentAccessibility(Front::new(client, actor))
    }

    pub fn bootstrap(&self) -> impl Future<Output = Result<Value>> + Send + 'static + use<> {
        self.0.field("bootstrap", json!({}), "state")
    }

    pub fn enable(&self) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done("enable", json!({}))
    }

    pub fn disable(&self) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done("disable", json!({}))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AccessibleWalker(Front);

impl AccessibleWalker {
    #[must_use]
    pub fn actor(&self) -> &ActorId {
        self.0.actor()
    }

    pub fn children(
        &self,
    ) -> impl Future<Output = Result<Vec<AccessibleForm>>> + Send + 'static + use<> {
        self.0.field("children", json!({}), "children")
    }

    pub fn accessible_for(
        &self,
        node: &ActorId,
    ) -> impl Future<Output = Result<Option<AccessibleForm>>> + Send + 'static + use<> {
        self.0
            .field("getAccessibleFor", json!({ "node": node }), "accessible")
    }

    pub fn ancestry(
        &self,
        accessible: &ActorId,
    ) -> impl Future<Output = Result<Vec<Value>>> + Send + 'static + use<> {
        self.0.field(
            "getAncestry",
            json!({ "accessible": accessible }),
            "ancestry",
        )
    }

    pub fn highlight(
        &self,
        accessible: &ActorId,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done(
            "highlightAccessible",
            json!({ "accessible": accessible, "options": { "duration": 0 } }),
        )
    }

    pub fn unhighlight(&self) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done("unhighlight", json!({}))
    }

    pub fn pick(&self) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done("pick", json!({}))
    }

    pub fn cancel_pick(&self) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done("cancelPick", json!({}))
    }

    pub fn start_audit(&self, types: &[&str]) {
        self.0
            .tell("startAudit", json!({ "options": { "types": types } }));
    }

    pub fn show_tabbing_order(
        &self,
        element: &ActorId,
    ) -> impl Future<Output = Result<Value>> + Send + 'static + use<> {
        self.0.field(
            "showTabbingOrder",
            json!({ "elm": element, "index": 0 }),
            "tabbingOrderInfo",
        )
    }

    pub fn hide_tabbing_order(&self) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done("hideTabbingOrder", json!({}))
    }

    #[must_use]
    pub fn accessible(&self, actor: &ActorId) -> Accessible {
        Accessible(Front::new(self.0.client(), actor.clone()))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Accessible(Front);

impl Accessible {
    pub fn children(
        &self,
    ) -> impl Future<Output = Result<Vec<AccessibleForm>>> + Send + 'static + use<> {
        self.0.field("children", json!({}), "children")
    }

    pub fn details(
        &self,
    ) -> impl Future<Output = Result<AccessibleDetails>> + Send + 'static + use<> {
        self.0.field("hydrate", json!({}), "properties")
    }

    pub fn relations(&self) -> impl Future<Output = Result<Vec<Value>>> + Send + 'static + use<> {
        self.0.field("getRelations", json!({}), "relations")
    }

    pub fn audit(&self) -> impl Future<Output = Result<Option<Value>>> + Send + 'static + use<> {
        self.0
            .field("audit", json!({ "options": { "types": null } }), "audit")
    }

    pub fn snapshot(&self) -> impl Future<Output = Result<Value>> + Send + 'static + use<> {
        self.0.field("snapshot", json!({}), "snapshot")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Simulator(Front);

impl Simulator {
    pub fn simulate(
        &self,
        simulation: Simulation,
    ) -> impl Future<Output = Result<bool>> + Send + 'static + use<> {
        let types: Vec<&str> = simulation.name().into_iter().collect();
        self.0.field(
            "simulate",
            json!({ "options": { "types": types } }),
            "value",
        )
    }
}
