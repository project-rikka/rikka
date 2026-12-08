use std::future::Future;
use std::sync::Arc;

use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value, json};

use crate::actor::ActorId;
use crate::client::Client;
use crate::error::{Error, Result};
use crate::front::{Front, LongString};

#[derive(Clone, Debug, PartialEq)]
pub enum Grip {
    Undefined,
    Null,
    Boolean(bool),
    Number(f64),
    NaN,
    Infinity,
    NegativeInfinity,
    NegativeZero,
    BigInt(String),
    String(LongString),
    Symbol { name: Option<String> },
    Object(Arc<ObjectGrip>),
    MapEntry { key: Box<Grip>, value: Box<Grip> },
}

#[derive(Clone, Debug, PartialEq)]
pub struct ObjectGrip {
    pub actor: ActorId,
    pub class: String,
    pub extensible: bool,
    pub frozen: bool,
    pub sealed: bool,
    pub is_error: bool,
    pub own_property_length: Option<u64>,
    pub preview: Option<Value>,
    pub raw: Value,
}

impl ObjectGrip {
    #[must_use]
    pub fn text(&self, name: &str) -> Option<&str> {
        self.raw.get(name).and_then(Value::as_str)
    }

    #[must_use]
    pub fn preview_kind(&self) -> Option<&str> {
        self.preview.as_ref()?.get("kind")?.as_str()
    }

    #[must_use]
    pub fn preview_field(&self, name: &str) -> Option<&Value> {
        self.preview.as_ref()?.get(name)
    }

    #[must_use]
    pub fn front(&self, client: &Client) -> ObjectFront {
        ObjectFront(Front::new(client, self.actor.clone()))
    }
}

impl Grip {
    #[must_use]
    pub fn from_value(value: &Value) -> Grip {
        match value {
            Value::Null => Grip::Null,
            Value::Bool(flag) => Grip::Boolean(*flag),
            Value::Number(number) => Grip::Number(number.as_f64().unwrap_or_default()),
            Value::String(text) => Grip::String(LongString::Short(text.clone())),
            Value::Array(_) => Grip::Undefined,
            Value::Object(fields) => Grip::from_fields(value, fields),
        }
    }

    fn from_fields(value: &Value, fields: &Map<String, Value>) -> Grip {
        let text = |name: &str| fields.get(name).and_then(Value::as_str).map(str::to_owned);
        let flag = |name: &str| {
            fields
                .get(name)
                .and_then(Value::as_bool)
                .unwrap_or_default()
        };
        match fields.get("type").and_then(Value::as_str) {
            Some("undefined") => Grip::Undefined,
            Some("null") => Grip::Null,
            Some("NaN") => Grip::NaN,
            Some("Infinity") => Grip::Infinity,
            Some("-Infinity") => Grip::NegativeInfinity,
            Some("-0") => Grip::NegativeZero,
            Some("BigInt") => Grip::BigInt(text("text").unwrap_or_default()),
            Some("longString") => {
                LongString::from_value(value).map_or(Grip::Undefined, Grip::String)
            }
            Some("symbol") => Grip::Symbol { name: text("name") },
            Some("mapEntry") => {
                let preview = fields.get("preview");
                let part = |name: &str| {
                    Box::new(
                        preview
                            .and_then(|preview| preview.get(name))
                            .map_or(Grip::Undefined, Grip::from_value),
                    )
                };
                Grip::MapEntry {
                    key: part("key"),
                    value: part("value"),
                }
            }
            Some("object") => match text("actor") {
                Some(actor) => Grip::Object(Arc::new(ObjectGrip {
                    actor: ActorId::from(actor.as_str()),
                    class: text("class").unwrap_or_else(|| "Object".to_owned()),
                    extensible: flag("extensible"),
                    frozen: flag("frozen"),
                    sealed: flag("sealed"),
                    is_error: flag("isError"),
                    own_property_length: fields.get("ownPropertyLength").and_then(Value::as_u64),
                    preview: fields.get("preview").cloned(),
                    raw: value.clone(),
                })),
                None => Grip::Undefined,
            },
            _ => Grip::Undefined,
        }
    }

    #[must_use]
    pub fn object(&self) -> Option<&Arc<ObjectGrip>> {
        match self {
            Grip::Object(object) => Some(object),
            _ => None,
        }
    }

    #[must_use]
    pub fn is_expandable(&self) -> bool {
        matches!(self, Grip::Object(_) | Grip::MapEntry { .. })
            || matches!(self, Grip::String(text) if !text.is_complete())
    }
}

impl<'de> Deserialize<'de> for Grip {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Grip, D::Error> {
        Ok(Grip::from_value(&Value::deserialize(deserializer)?))
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct PropertyDescriptor {
    pub value: Option<Grip>,
    pub getter: Option<Grip>,
    pub setter: Option<Grip>,
    pub enumerable: bool,
    pub writable: bool,
    pub configurable: bool,
}

impl PropertyDescriptor {
    fn from_value(value: &Value) -> PropertyDescriptor {
        let flag = |name: &str| value.get(name).and_then(Value::as_bool).unwrap_or_default();
        let grip = |name: &str| value.get(name).map(Grip::from_value);
        PropertyDescriptor {
            value: grip("value"),
            getter: grip("get"),
            setter: grip("set"),
            enumerable: flag("enumerable"),
            writable: flag("writable"),
            configurable: flag("configurable"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Property {
    pub name: String,
    pub descriptor: PropertyDescriptor,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Properties {
    pub prototype: Option<Grip>,
    pub own: Vec<Property>,
    pub getters: Vec<Property>,
    pub symbols: Vec<Property>,
}

fn own_properties(value: &Value) -> Vec<Property> {
    value
        .get("ownProperties")
        .and_then(Value::as_object)
        .map(|properties| {
            properties
                .iter()
                .map(|(name, descriptor)| Property {
                    name: name.clone(),
                    descriptor: PropertyDescriptor::from_value(descriptor),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn own_symbols(value: &Value) -> Vec<Property> {
    value
        .get("ownSymbols")
        .and_then(Value::as_array)
        .map(|symbols| {
            symbols
                .iter()
                .map(|symbol| Property {
                    name: symbol
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                    descriptor: symbol
                        .get("descriptor")
                        .map(PropertyDescriptor::from_value)
                        .unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn safe_getters(value: &Value) -> Vec<Property> {
    value
        .get("safeGetterValues")
        .and_then(Value::as_object)
        .map(|getters| {
            getters
                .iter()
                .map(|(name, getter)| Property {
                    name: name.clone(),
                    descriptor: PropertyDescriptor {
                        value: getter.get("getterValue").map(Grip::from_value),
                        enumerable: getter
                            .get("enumerable")
                            .and_then(Value::as_bool)
                            .unwrap_or_default(),
                        writable: getter
                            .get("writable")
                            .and_then(Value::as_bool)
                            .unwrap_or_default(),
                        ..PropertyDescriptor::default()
                    },
                })
                .collect()
        })
        .unwrap_or_default()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct EnumOptions {
    pub indexed_only: bool,
    pub named_only: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Completion {
    Returned(Grip),
    Threw(Grip),
    Terminated,
}

impl Completion {
    fn from_value(value: &Value) -> Completion {
        if let Some(returned) = value.get("return") {
            Completion::Returned(Grip::from_value(returned))
        } else if let Some(thrown) = value.get("throw") {
            Completion::Threw(Grip::from_value(thrown))
        } else {
            Completion::Terminated
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PromiseState {
    pub state: String,
    pub value: Option<Grip>,
    pub reason: Option<Grip>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ObjectFront(Front);

impl ObjectFront {
    #[must_use]
    pub fn new(front: Front) -> ObjectFront {
        ObjectFront(front)
    }

    #[must_use]
    pub fn actor(&self) -> &ActorId {
        self.0.actor()
    }

    pub fn properties(&self) -> impl Future<Output = Result<Properties>> + Send + 'static + use<> {
        let reply = self.0.call::<Value>("prototypeAndProperties", json!({}));
        async move {
            let reply = reply.await?;
            Ok(Properties {
                prototype: reply.get("prototype").map(Grip::from_value),
                own: own_properties(&reply),
                getters: safe_getters(&reply),
                symbols: own_symbols(&reply),
            })
        }
    }

    pub fn enum_properties(
        &self,
        options: EnumOptions,
    ) -> impl Future<Output = Result<PropertyIterator>> + Send + 'static {
        let reply = self.0.call::<Value>(
            "enumProperties",
            json!({
                "options": {
                    "ignoreNonIndexedProperties": options.indexed_only,
                    "ignoreIndexedProperties": options.named_only,
                    "sort": true,
                }
            }),
        );
        PropertyIterator::from_reply(self.0.client().clone(), self.0.actor().clone(), reply)
    }

    pub fn enum_entries(&self) -> impl Future<Output = Result<PropertyIterator>> + Send + 'static {
        let reply = self.0.call::<Value>("enumEntries", json!({}));
        PropertyIterator::from_reply(self.0.client().clone(), self.0.actor().clone(), reply)
    }

    pub fn enum_symbols(&self) -> impl Future<Output = Result<PropertyIterator>> + Send + 'static {
        let reply = self.0.call::<Value>("enumSymbols", json!({}));
        PropertyIterator::from_reply(self.0.client().clone(), self.0.actor().clone(), reply)
    }

    pub fn property_value(
        &self,
        name: &str,
    ) -> impl Future<Output = Result<Completion>> + Send + 'static + use<> {
        let reply = self.0.field::<Value>(
            "propertyValue",
            json!({ "name": name, "receiverId": null }),
            "value",
        );
        async move { Ok(Completion::from_value(&reply.await?)) }
    }

    pub fn promise_state(
        &self,
    ) -> impl Future<Output = Result<PromiseState>> + Send + 'static + use<> {
        let reply = self
            .0
            .field::<Value>("promiseState", json!({}), "promiseState");
        async move {
            let state = reply.await?;
            Ok(PromiseState {
                state: state
                    .get("state")
                    .and_then(Value::as_str)
                    .unwrap_or("pending")
                    .to_owned(),
                value: state.get("value").map(Grip::from_value),
                reason: state.get("reason").map(Grip::from_value),
            })
        }
    }

    pub fn proxy_slots(
        &self,
    ) -> impl Future<Output = Result<(Grip, Grip)>> + Send + 'static + use<> {
        let reply = self.0.call::<Value>("proxySlots", json!({}));
        async move {
            let reply = reply.await?;
            let slot = |name: &str| reply.get(name).map_or(Grip::Undefined, Grip::from_value);
            Ok((slot("proxyTarget"), slot("proxyHandler")))
        }
    }

    pub fn release(&self) {
        self.0.release();
    }
}

#[derive(Clone, Debug)]
pub struct PropertyIterator {
    front: Front,
    pub count: u64,
}

impl PropertyIterator {
    async fn from_reply(
        client: Client,
        owner: ActorId,
        reply: impl Future<Output = Result<Value>> + Send + 'static,
    ) -> Result<PropertyIterator> {
        let reply = reply.await?;
        let iterator = reply
            .get("iterator")
            .ok_or_else(|| Error::malformed(&owner, "no iterator"))?;
        let actor = iterator
            .get("actor")
            .and_then(Value::as_str)
            .ok_or_else(|| Error::malformed(&owner, "iterator without an actor"))?;
        Ok(PropertyIterator {
            front: Front::new(&client, ActorId::from(actor)),
            count: iterator
                .get("count")
                .and_then(Value::as_u64)
                .unwrap_or_default(),
        })
    }

    pub fn slice(
        &self,
        start: u64,
        count: u64,
    ) -> impl Future<Output = Result<Vec<Property>>> + Send + 'static + use<> {
        let reply = self
            .front
            .call::<Value>("slice", json!({ "start": start, "count": count }));
        async move {
            let reply = reply.await?;
            let mut properties = own_properties(&reply);
            properties.extend(own_symbols(&reply));
            Ok(properties)
        }
    }

    pub fn all(&self) -> impl Future<Output = Result<Vec<Property>>> + Send + 'static + use<> {
        let reply = self.front.call::<Value>("all", json!({}));
        async move {
            let reply = reply.await?;
            let mut properties = own_properties(&reply);
            properties.extend(own_symbols(&reply));
            Ok(properties)
        }
    }

    pub fn release(&self) {
        self.front.release();
    }
}
