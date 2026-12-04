use rikka_secrets_protocol::names::{
    COLLECTION_INTERFACE, ITEM_INTERFACE, PROMPT_INTERFACE, SERVICE_INTERFACE, SESSION_INTERFACE,
};
use zbus::Message;
use zbus::zvariant::{Signature, Structure, Value};

const SECRET_INTERFACES: [&str; 5] = [
    SERVICE_INTERFACE,
    COLLECTION_INTERFACE,
    ITEM_INTERFACE,
    SESSION_INTERFACE,
    PROMPT_INTERFACE,
];

const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const INTROSPECTABLE: &str = "org.freedesktop.DBus.Introspectable";
const PEER: &str = "org.freedesktop.DBus.Peer";

pub(crate) fn admits_call(call: &Message) -> bool {
    match call
        .header()
        .interface()
        .map(|interface| interface.as_str())
    {
        Some(INTROSPECTABLE | PEER) => true,
        Some(interface) => concerns_secrets(interface, call),
        None => false,
    }
}

pub(crate) fn admits_signal(signal: &Message) -> bool {
    signal
        .header()
        .interface()
        .is_some_and(|interface| concerns_secrets(interface.as_str(), signal))
}

fn concerns_secrets(interface: &str, message: &Message) -> bool {
    match interface {
        PROPERTIES => named_interface(message)
            .is_some_and(|named| SECRET_INTERFACES.contains(&named.as_str())),
        interface => SECRET_INTERFACES.contains(&interface),
    }
}

fn named_interface(message: &Message) -> Option<String> {
    let body = message.body();
    match body.signature() {
        Signature::Str => body.deserialize::<String>().ok(),
        Signature::Structure(_) => {
            match body.deserialize::<Structure<'_>>().ok()?.fields().first()? {
                Value::Str(named) => Some(named.to_string()),
                _ => None,
            }
        }
        _ => None,
    }
}
