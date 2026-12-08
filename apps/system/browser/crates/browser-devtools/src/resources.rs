use serde_json::Value;

use crate::client::ActorEvent;

macro_rules! resource_kinds {
    ($($variant:ident = $name:literal,)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum ResourceKind {
            $($variant,)*
        }

        impl ResourceKind {
            #[must_use]
            pub const fn name(self) -> &'static str {
                match self {
                    $(ResourceKind::$variant => $name,)*
                }
            }

            #[must_use]
            pub fn from_name(name: &str) -> Option<ResourceKind> {
                match name {
                    $($name => Some(ResourceKind::$variant),)*
                    _ => None,
                }
            }
        }
    };
}

resource_kinds! {
    ConsoleMessage = "console-message",
    ErrorMessage = "error-message",
    CssMessage = "css-message",
    PlatformMessage = "platform-message",
    DocumentEvent = "document-event",
    NetworkEvent = "network-event",
    NetworkEventStacktrace = "network-event-stacktrace",
    NetworkEventDecodedBodySize = "network-event-decoded-body-size",
    Source = "source",
    Stylesheet = "stylesheet",
    ThreadState = "thread-state",
    CssChange = "css-change",
    CssRegisteredProperties = "css-registered-properties",
    Reflow = "reflow",
    Websocket = "websocket",
    ServerSentEvent = "server-sent-event",
    Cookies = "cookies",
    LocalStorage = "local-storage",
    SessionStorage = "session-storage",
    IndexedDb = "indexed-db",
    CacheStorage = "Cache",
    ExtensionStorage = "extension-storage",
    SessionHistory = "session-history",
    LastPrivateContextExit = "last-private-context-exit",
}

#[derive(Clone, Debug, PartialEq)]
pub struct ResourceUpdate {
    pub resource_id: String,
    pub updates: Value,
    pub nested: Option<Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ResourceChange {
    Available(ResourceKind, Vec<Value>),
    Updated(ResourceKind, Vec<ResourceUpdate>),
    Destroyed(ResourceKind, Vec<Value>),
}

#[must_use]
pub fn resource_id(resource: &Value) -> Option<String> {
    match resource.get("resourceId")? {
        Value::String(id) => Some(id.clone()),
        Value::Number(id) => Some(id.to_string()),
        _ => None,
    }
}

#[must_use]
pub fn resource_changes(event: &ActorEvent) -> Vec<ResourceChange> {
    let wrap: fn(ResourceKind, Vec<Value>) -> ResourceChange = match event.kind.as_str() {
        "resources-available-array" => ResourceChange::Available,
        "resources-destroyed-array" => ResourceChange::Destroyed,
        "resources-updated-array" => |kind, updates| {
            ResourceChange::Updated(
                kind,
                updates
                    .into_iter()
                    .filter_map(|update| {
                        Some(ResourceUpdate {
                            resource_id: resource_id(&update)?,
                            updates: update
                                .get("resourceUpdates")
                                .cloned()
                                .unwrap_or(Value::Null),
                            nested: update.get("nestedResourceUpdates").cloned(),
                        })
                    })
                    .collect(),
            )
        },
        _ => return Vec::new(),
    };
    event
        .packet
        .get("array")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let entry = entry.as_array()?;
            let kind = ResourceKind::from_name(entry.first()?.as_str()?)?;
            let items = entry.get(1)?.as_array()?.clone();
            Some(wrap(kind, items))
        })
        .collect()
}
