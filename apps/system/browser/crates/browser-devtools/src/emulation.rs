use std::future::Future;

use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::actor::ActorId;
use crate::client::Client;
use crate::error::Result;
use crate::front::Front;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ColorSchemeSimulation {
    #[default]
    None,
    Light,
    Dark,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Configuration {
    pub cache_disabled: Option<bool>,
    pub javascript_enabled: Option<bool>,
    pub color_scheme: Option<ColorSchemeSimulation>,
    pub print_simulation: Option<bool>,
    pub reduced_motion: Option<bool>,
    pub custom_user_agent: Option<String>,
    pub override_dppx: Option<f64>,
    pub touch_events: Option<bool>,
    pub reload_on_touch_toggle: Option<bool>,
    pub service_workers_testing: Option<bool>,
    pub offline: Option<bool>,
    pub orientation: Option<(String, u32)>,
}

impl Configuration {
    fn to_value(&self) -> Value {
        let mut fields = Map::new();
        let mut put = |name: &str, value: Value| {
            fields.insert(name.to_owned(), value);
        };
        if let Some(disabled) = self.cache_disabled {
            put("cacheDisabled", json!(disabled));
        }
        if let Some(enabled) = self.javascript_enabled {
            put("javascriptEnabled", json!(enabled));
        }
        if let Some(scheme) = self.color_scheme {
            put(
                "colorSchemeSimulation",
                match scheme {
                    ColorSchemeSimulation::None => Value::Null,
                    ColorSchemeSimulation::Light => json!("light"),
                    ColorSchemeSimulation::Dark => json!("dark"),
                },
            );
        }
        if let Some(print) = self.print_simulation {
            put("printSimulationEnabled", json!(print));
        }
        if let Some(reduced) = self.reduced_motion {
            put(
                "reducedMotionEmulation",
                match reduced {
                    true => json!("reduce"),
                    false => Value::Null,
                },
            );
        }
        if let Some(agent) = &self.custom_user_agent {
            put("customUserAgent", json!(agent));
        }
        if let Some(dppx) = self.override_dppx {
            put("overrideDPPX", json!(dppx));
        }
        if let Some(touch) = self.touch_events {
            put(
                "touchEventsOverride",
                match touch {
                    true => json!("enabled"),
                    false => json!("none"),
                },
            );
        }
        if let Some(reload) = self.reload_on_touch_toggle {
            put("reloadOnTouchSimulationToggle", json!(reload));
        }
        if let Some(testing) = self.service_workers_testing {
            put("serviceWorkersTestingEnabled", json!(testing));
        }
        if let Some(offline) = self.offline {
            put("setTabOffline", json!(offline));
        }
        if let Some((kind, angle)) = &self.orientation {
            put(
                "rdmPaneOrientation",
                json!({ "type": kind, "angle": angle }),
            );
        }
        Value::Object(fields)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TargetConfiguration(Front);

impl TargetConfiguration {
    #[must_use]
    pub fn new(front: Front) -> TargetConfiguration {
        TargetConfiguration(front)
    }

    pub fn update(
        &self,
        configuration: &Configuration,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done(
            "updateConfiguration",
            json!({ "configuration": configuration.to_value() }),
        )
    }

    pub fn is_javascript_enabled(
        &self,
    ) -> impl Future<Output = Result<bool>> + Send + 'static + use<> {
        self.0
            .field("isJavascriptEnabled", json!({}), "javascriptEnabled")
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct ScreenshotRequest {
    pub full_page: bool,
    pub selector: Option<String>,
    pub node: Option<ActorId>,
    pub dpr: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Screenshot {
    #[serde(default)]
    pub data: Option<String>,
    #[serde(default)]
    pub width: Option<f64>,
    #[serde(default)]
    pub height: Option<f64>,
    #[serde(default)]
    pub filename: Option<String>,
    #[serde(default)]
    pub error: Option<Value>,
    #[serde(default)]
    pub messages: Vec<Value>,
}

pub fn capture_screenshot(
    client: &Client,
    content: &ActorId,
    parent: &ActorId,
    browsing_context: u64,
    request: &ScreenshotRequest,
) -> impl Future<Output = Result<Screenshot>> + Send + 'static + use<> {
    let args = json!({
        "fullpage": request.full_page,
        "selector": request.selector,
        "nodeActorID": request.node,
    });
    let prepare = Front::new(client, content.clone()).field::<Value>(
        "prepareCapture",
        json!({ "args": args }),
        "value",
    );
    let parent = Front::new(client, parent.clone());
    let request = request.clone();
    async move {
        let prepared = prepare.await?;
        if let Some(error) = prepared.get("error").filter(|error| !error.is_null()) {
            return Ok(Screenshot {
                data: None,
                width: None,
                height: None,
                filename: None,
                error: Some(error.clone()),
                messages: prepared
                    .get("messages")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default(),
            });
        }
        let dpr = request
            .dpr
            .or_else(|| prepared.get("windowDpr").and_then(Value::as_f64))
            .unwrap_or(1.0);
        let zoom = prepared
            .get("windowZoom")
            .and_then(Value::as_f64)
            .unwrap_or(1.0);
        let capture = json!({
            "fullpage": request.full_page,
            "selector": request.selector,
            "rect": prepared.get("rect").cloned().unwrap_or(Value::Null),
            "dpr": dpr.to_string(),
            "snapshotScale": dpr * zoom,
            "browsingContextID": browsing_context,
            "disableFlash": false,
        });
        parent
            .field::<Screenshot>("capture", json!({ "args": capture }), "value")
            .await
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Responsive(Front);

impl Responsive {
    #[must_use]
    pub fn new(client: &Client, actor: ActorId) -> Responsive {
        Responsive(Front::new(client, actor))
    }

    pub fn set_element_picker(
        &self,
        enabled: bool,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done(
            "setElementPickerState",
            json!({ "state": enabled, "pickerType": "element" }),
        )
    }
}
