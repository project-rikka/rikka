use std::sync::{Arc, Weak};

use rikka_app_manifest::LANGUAGE_KEY;
use rikka_seam::net::SocketClient;
use rikka_settings::seam::{Settings as Store, protocol};
use rikka_settings::{Error, Key, Schema, Value, ValueType};
use rikka_sync::Mutex;

use crate::abi::{AnyThread, Closure, violation};
use crate::application::on_app_thread;
use crate::error;
use crate::ffi;
use crate::window;

type Listener = Arc<Closure<ffi::SettingFn, AnyThread>>;

static LISTENER: Mutex<Option<Listener>> = Mutex::new(None);

#[derive(Debug)]
pub(crate) struct Settings {
    schema: Schema,
    store: Mutex<Option<Store>>,
}

impl Settings {
    pub(crate) fn open(schema: Schema) -> Arc<Settings> {
        let store = Store::open(schema.clone())
            .inspect_err(|error| {
                tracing::warn!(
                    "failed to open `{}`, using defaults: {error}",
                    schema.domain()
                );
            })
            .ok();
        let shared = store.as_ref().is_some_and(Store::is_shared);
        let settings = Arc::new(Settings {
            schema,
            store: Mutex::new(store),
        });
        if shared {
            follow_session(Arc::downgrade(&settings));
        }
        settings
    }

    pub(crate) fn read(&self, key: &str, expected: ValueType) -> Value {
        let declared = self.declared(key, expected);
        self.store
            .lock()
            .as_ref()
            .and_then(|store| {
                store
                    .store()
                    .resolve(key)
                    .ok()
                    .map(|resolved| resolved.value.clone())
            })
            .unwrap_or_else(|| declared.default_value().clone())
    }

    pub(crate) fn string(&self, key: &str) -> String {
        match self.read(key, ValueType::String) {
            Value::String(text) => text,
            other => unreachable!("a text setting resolved to {other:?}"),
        }
    }

    pub(crate) fn write(&self, key: &str, value: Value) -> ffi::Status {
        self.declared(key, value.value_type());
        self.update(Watched::Key(key), |store| store.set_value(key, value))
    }

    pub(crate) fn write_json(&self, key: &str, json: &str) -> ffi::Status {
        let declared = self.key_type(key);
        if !matches!(declared, ValueType::List | ValueType::Table) {
            violation(format!("`{key}` holds {declared:?}, not a list or table"));
        }
        match serde_json::from_str::<Value>(json) {
            Ok(value) if value.value_type() == declared => {
                self.update(Watched::Key(key), |store| store.set_value(key, value))
            }
            Ok(value) => error::fail(
                ffi::Status::Invalid,
                format!(
                    "`{key}` holds a {declared:?}, not a {:?}",
                    value.value_type()
                ),
            ),
            Err(reason) => error::fail(ffi::Status::Invalid, format!("invalid JSON: {reason}")),
        }
    }

    pub(crate) fn reset(&self, key: &str) -> ffi::Status {
        self.key(key);
        self.update(Watched::Key(key), |store| store.reset(key))
    }

    pub(crate) fn is_locked(&self, key: &str) -> bool {
        self.key(key);
        self.store
            .lock()
            .as_ref()
            .is_some_and(|store| store.is_locked(key))
    }

    pub(crate) fn key_type(&self, key: &str) -> ValueType {
        self.key(key).value_type()
    }

    pub(crate) fn on_change(callback: Closure<ffi::SettingFn, AnyThread>) {
        *LISTENER.lock() = Some(Arc::new(callback));
    }

    fn key(&self, key: &str) -> &Key {
        self.schema.key_named(key).unwrap_or_else(|| {
            violation(format!(
                "`{key}` is not a setting of {}",
                self.schema.domain()
            ))
        })
    }

    fn declared(&self, key: &str, expected: ValueType) -> &Key {
        let declared = self.key(key);
        if declared.value_type() != expected {
            violation(format!(
                "`{key}` holds {:?}, not {expected:?}",
                declared.value_type()
            ));
        }
        declared
    }

    fn update(
        &self,
        watched: Watched<'_>,
        change: impl FnOnce(&mut Store) -> rikka_settings::Result<()>,
    ) -> ffi::Status {
        let outcome = {
            let mut store = self.store.lock();
            let Some(store) = store.as_mut() else {
                return error::fail(ffi::Status::Failed, "the settings could not be opened");
            };
            let keys: Vec<&Key> = match watched {
                Watched::Key(name) => vec![self.key(name)],
                Watched::All => self.schema.keys().iter().collect(),
            };
            let before = values(store, &keys);
            let outcome = change(store);
            let after = values(store, &keys);
            announce(
                keys.iter()
                    .zip(before.iter().zip(&after))
                    .filter(|(_, (before, after))| before != after)
                    .map(|(key, _)| key.name().to_owned())
                    .collect(),
            );
            outcome
        };
        match outcome {
            Ok(()) => ffi::Status::Ok,
            Err(error @ Error::Locked { .. }) => error::fail(ffi::Status::Locked, error),
            Err(error @ Error::Refused { .. }) => error::fail(ffi::Status::Invalid, error),
            Err(error) => error::fail(ffi::Status::Failed, error),
        }
    }
}

#[derive(Clone, Copy)]
enum Watched<'a> {
    Key(&'a str),
    All,
}

fn values(store: &Store, keys: &[&Key]) -> Vec<Option<Value>> {
    keys.iter()
        .map(|key| {
            store
                .store()
                .resolve(key.name())
                .ok()
                .map(|resolved| resolved.value.clone())
        })
        .collect()
}

fn announce(keys: Vec<String>) {
    if keys.is_empty() {
        return;
    }
    on_app_thread(move || {
        for key in &keys {
            if key == LANGUAGE_KEY
                && let Some(services) = crate::application::current_services()
            {
                let tag = services.settings().string(LANGUAGE_KEY);
                rikka_i18n::choose_language(Some(tag.as_str()).filter(|tag| !tag.is_empty()));
            }
            let listener = LISTENER.lock().clone();
            if let Some(listener) = listener {
                let _entry = crate::abi::enter("rk_setting_fn");
                listener.call(key);
            }
        }
        window::invalidate_all();
    });
}

fn follow_session(settings: Weak<Settings>) {
    let spawned = std::thread::Builder::new()
        .name("rikka-sdk-settings".to_owned())
        .spawn(move || {
            let connection = match SocketClient::from_env() {
                Ok(connection) => connection,
                Err(reason) => {
                    tracing::debug!("not following settings changes: {reason}");
                    return;
                }
            };
            let mut events = connection.client().poll_events(Some(protocol::CAPABILITY));
            while let Some(delivery) = events.blocking_next() {
                let Some(settings) = settings.upgrade() else {
                    return;
                };
                let domain = settings.schema.domain().to_owned();
                let followed = match delivery {
                    rikka_seam::Delivery::Event(event) => {
                        match protocol::changed(&event, &domain) {
                            Some(changed) => settings.update(Watched::All, |store| {
                                store.apply_change(&changed);
                                Ok(())
                            }),
                            None => ffi::Status::Ok,
                        }
                    }
                    rikka_seam::Delivery::Lagged(_) => {
                        settings.update(Watched::All, Store::refresh)
                    }
                };
                if followed != ffi::Status::Ok {
                    tracing::warn!("failed to reread `{domain}` from the session");
                }
            }
        });
    if let Err(error) = spawned {
        tracing::warn!("failed to follow settings changes: {error}");
    }
}
