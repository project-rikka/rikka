use std::future::Future;

use serde::Deserialize;
use serde_json::{Value, json};

use crate::actor::ActorId;
use crate::client::Client;
use crate::error::{Error, Result};
use crate::front::Front;
use crate::resources::ResourceKind;

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Globals {
    pub perf_actor: Option<ActorId>,
    pub screenshot_actor: Option<ActorId>,
    pub preference_actor: Option<ActorId>,
    pub device_actor: Option<ActorId>,
    pub parent_accessibility_actor: Option<ActorId>,
    pub rikka_tools_actor: Option<ActorId>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Root(Front);

impl Root {
    #[must_use]
    pub fn new(client: &Client) -> Root {
        Root(Front::new(client, ActorId::from("root")))
    }

    pub fn globals(&self) -> impl Future<Output = Result<Globals>> + Send + 'static + use<> {
        self.0.call("getRoot", json!({}))
    }

    pub fn tab(
        &self,
        browser_id: u64,
    ) -> impl Future<Output = Result<TabDescriptor>> + Send + 'static + use<> {
        let reply = self
            .0
            .field::<TabForm>("getTab", json!({ "browserId": browser_id }), "tab");
        let client = self.0.client().clone();
        async move {
            let form = reply.await?;
            Ok(TabDescriptor {
                front: Front::new(&client, form.actor),
                browser_id: form.browser_id,
            })
        }
    }

    pub fn service_worker_registrations(
        &self,
    ) -> impl Future<Output = Result<Vec<RegistrationForm>>> + Send + 'static + use<> {
        self.0
            .field("listServiceWorkerRegistrations", json!({}), "registrations")
    }

    pub fn workers(
        &self,
    ) -> impl Future<Output = Result<Vec<WorkerForm>>> + Send + 'static + use<> {
        self.0.field("listWorkers", json!({}), "workers")
    }

    #[must_use]
    pub fn actor(&self) -> &ActorId {
        self.0.actor()
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TabForm {
    actor: ActorId,
    browser_id: u64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistrationForm {
    pub actor: ActorId,
    #[serde(default)]
    pub scope: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub registration_state: Option<String>,
    #[serde(default)]
    pub last_update_time: Option<f64>,
    #[serde(default)]
    pub evaluating_worker: Option<Value>,
    #[serde(default)]
    pub installing_worker: Option<Value>,
    #[serde(default)]
    pub waiting_worker: Option<Value>,
    #[serde(default)]
    pub active_worker: Option<Value>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkerForm {
    pub actor: ActorId,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub r#type: u32,
    #[serde(default)]
    pub id: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TabDescriptor {
    front: Front,
    pub browser_id: u64,
}

impl TabDescriptor {
    pub fn watcher(&self) -> impl Future<Output = Result<Watcher>> + Send + 'static + use<> {
        let reply = self.front.call::<Value>(
            "getWatcher",
            json!({ "isServerTargetSwitchingEnabled": true, "isPopupDebuggingEnabled": false }),
        );
        let client = self.front.client().clone();
        let actor = self.front.actor().clone();
        async move {
            let reply = reply.await?;
            let watcher = reply
                .get("actor")
                .and_then(Value::as_str)
                .ok_or_else(|| Error::malformed(&actor, "watcher without an actor"))?;
            Ok(Watcher(Front::new(&client, ActorId::from(watcher))))
        }
    }

    pub fn reload(
        &self,
        bypass_cache: bool,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.front
            .done("reloadDescriptor", json!({ "bypassCache": bypass_cache }))
    }

    pub fn navigate(&self, url: &str) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.front
            .done("navigateTo", json!({ "url": url, "waitForLoad": false }))
    }

    #[must_use]
    pub fn actor(&self) -> &ActorId {
        self.front.actor()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetKind {
    Frame,
    Worker,
    ServiceWorker,
    SharedWorker,
    Process,
    ContentScript,
}

impl TargetKind {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            TargetKind::Frame => "frame",
            TargetKind::Worker => "worker",
            TargetKind::ServiceWorker => "service_worker",
            TargetKind::SharedWorker => "shared_worker",
            TargetKind::Process => "process",
            TargetKind::ContentScript => "content_script",
        }
    }

    fn from_name(name: &str) -> Option<TargetKind> {
        [
            TargetKind::Frame,
            TargetKind::Worker,
            TargetKind::ServiceWorker,
            TargetKind::SharedWorker,
            TargetKind::Process,
            TargetKind::ContentScript,
        ]
        .into_iter()
        .find(|kind| kind.name() == name)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TargetForm {
    pub actor: ActorId,
    pub kind: TargetKind,
    pub browsing_context_id: Option<u64>,
    pub inner_window_id: Option<u64>,
    pub is_top_level: bool,
    pub is_popup: bool,
    pub title: String,
    pub url: String,
    raw: Value,
}

impl TargetForm {
    #[must_use]
    pub fn from_value(value: &Value) -> Option<TargetForm> {
        let text = |name: &str| {
            value
                .get(name)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        Some(TargetForm {
            actor: ActorId::from(value.get("actor")?.as_str()?),
            kind: TargetKind::from_name(value.get("targetType")?.as_str()?)?,
            browsing_context_id: value.get("browsingContextID").and_then(Value::as_u64),
            inner_window_id: value.get("innerWindowId").and_then(Value::as_u64),
            is_top_level: value
                .get("isTopLevelTarget")
                .and_then(Value::as_bool)
                .unwrap_or_default(),
            is_popup: value
                .get("isPopup")
                .and_then(Value::as_bool)
                .unwrap_or_default(),
            title: text("title"),
            url: text("url"),
            raw: value.clone(),
        })
    }

    #[must_use]
    pub fn scoped(&self, name: &str) -> Option<ActorId> {
        self.raw
            .get(name)
            .and_then(Value::as_str)
            .map(ActorId::from)
    }

    #[must_use]
    pub fn label(&self) -> &str {
        match self.url.is_empty() {
            true => &self.title,
            false => &self.url,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Watcher(Front);

impl Watcher {
    #[must_use]
    pub fn actor(&self) -> &ActorId {
        self.0.actor()
    }

    pub fn watch_targets(
        &self,
        kind: TargetKind,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0
            .done("watchTargets", json!({ "targetType": kind.name() }))
    }

    pub fn unwatch_targets(&self, kind: TargetKind) {
        self.0.tell(
            "unwatchTargets",
            json!({ "targetType": kind.name(), "options": null }),
        );
    }

    pub fn watch_resources(
        &self,
        kinds: &[ResourceKind],
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        let names: Vec<&str> = kinds.iter().map(|kind| kind.name()).collect();
        self.0
            .done("watchResources", json!({ "resourceTypes": names }))
    }

    pub fn unwatch_resources(&self, kinds: &[ResourceKind]) {
        let names: Vec<&str> = kinds.iter().map(|kind| kind.name()).collect();
        self.0
            .tell("unwatchResources", json!({ "resourceTypes": names }));
    }

    pub fn clear_resources(&self, kinds: &[ResourceKind]) {
        let names: Vec<&str> = kinds.iter().map(|kind| kind.name()).collect();
        self.0
            .tell("clearResources", json!({ "resourceTypes": names }));
    }

    fn scoped_actor(
        &self,
        request: &'static str,
        field: &'static str,
    ) -> impl Future<Output = Result<Front>> + Send + 'static + use<> {
        let reply = self.0.field::<Value>(request, json!({}), field);
        let client = self.0.client().clone();
        let actor = self.0.actor().clone();
        async move {
            let form = reply.await?;
            let id = form
                .get("actor")
                .and_then(Value::as_str)
                .ok_or_else(|| Error::malformed(&actor, format!("{field} without an actor")))?;
            Ok(Front::new(&client, ActorId::from(id)))
        }
    }

    pub fn network_parent(&self) -> impl Future<Output = Result<Front>> + Send + 'static + use<> {
        self.scoped_actor("getNetworkParentActor", "network")
    }

    pub fn breakpoint_list(&self) -> impl Future<Output = Result<Front>> + Send + 'static + use<> {
        self.scoped_actor("getBreakpointListActor", "breakpointList")
    }

    pub fn blackboxing(&self) -> impl Future<Output = Result<Front>> + Send + 'static + use<> {
        self.scoped_actor("getBlackboxingActor", "blackboxing")
    }

    pub fn target_configuration(
        &self,
    ) -> impl Future<Output = Result<Front>> + Send + 'static + use<> {
        self.scoped_actor("getTargetConfigurationActor", "configuration")
    }

    pub fn thread_configuration(
        &self,
    ) -> impl Future<Output = Result<Front>> + Send + 'static + use<> {
        self.scoped_actor("getThreadConfigurationActor", "configuration")
    }
}
