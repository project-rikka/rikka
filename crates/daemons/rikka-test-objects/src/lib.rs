use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use futures_util::StreamExt;
use rikka_sync::{Mutex, MutexGuard};
use serde::Serialize;
use zbus::message::{Header, Type};
use zbus::{Connection, DynamicType, Message, MessageStream, ObjectPath, OwnedVariant, Variant};

const OBJECT_MANAGER: &str = "org.freedesktop.DBus.ObjectManager";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const UNKNOWN_METHOD: &str = "org.freedesktop.DBus.Error.UnknownMethod";
const BUS: &str = "org.freedesktop.DBus";
const BUS_PATH: &str = "/org/freedesktop/DBus";
const MONITORING: &str = "org.freedesktop.DBus.Monitoring";

type Values = HashMap<String, OwnedVariant>;
type Interfaces = HashMap<String, Values>;
type Answer = Box<dyn Fn(&Header<'_>) -> zbus::Result<Message> + Send>;
type Method = (String, String, String);

#[derive(Default)]
struct Tree {
    objects: HashMap<String, Interfaces>,
    answers: HashMap<Method, Answer>,
    heard: HashMap<Method, Vec<Sender<()>>>,
    before_read: Vec<(String, String, String, OwnedVariant)>,
}

fn method(path: &str, interface: &str, member: &str) -> Method {
    (path.to_owned(), interface.to_owned(), member.to_owned())
}

pub struct FakeService {
    connection: Connection,
    name: String,
    root: String,
    tree: Arc<Mutex<Tree>>,
}

impl FakeService {
    #[must_use]
    pub fn serve(name: &str, root: &str) -> FakeService {
        let connection =
            zbus::block_on(Connection::session()).expect("the private bus should accept a client");
        let tree = Arc::new(Mutex::new(Tree::default()));
        let mut calls = MessageStream::from(&connection);
        let answering = (connection.clone(), root.to_owned(), Arc::clone(&tree));
        std::thread::Builder::new()
            .name("rikka-test-objects".to_owned())
            .spawn(move || {
                let (connection, root, tree) = answering;
                while let Some(message) = zbus::block_on(calls.next()) {
                    if let Ok(message) = message
                        && message.message_type() == Type::MethodCall
                    {
                        answer(&connection, &root, &tree, &message);
                    }
                }
            })
            .expect("the fake service thread should start");
        zbus::block_on(connection.request_name(name))
            .expect("the private bus should grant the name");
        FakeService {
            connection,
            name: name.to_owned(),
            root: root.to_owned(),
            tree,
        }
    }

    pub fn add<'v>(
        &self,
        path: &str,
        interface: &str,
        properties: impl IntoIterator<Item = (&'static str, Variant<'v>)>,
    ) {
        let values: Values = properties
            .into_iter()
            .map(|(key, value)| (key.to_owned(), owned(value)))
            .collect();
        let announced = HashMap::from([(interface.to_owned(), copied(&values))]);
        self.tree()
            .objects
            .entry(path.to_owned())
            .or_default()
            .insert(interface.to_owned(), values);
        self.signal(
            &self.root,
            OBJECT_MANAGER,
            "InterfacesAdded",
            &(object_path(path), announced),
        );
    }

    pub fn remove(&self, path: &str, interface: &str) {
        let mut tree = self.tree();
        if let Some(object) = tree.objects.get_mut(path) {
            object.remove(interface);
            if object.is_empty() {
                tree.objects.remove(path);
            }
        }
        drop(tree);
        self.signal(
            &self.root,
            OBJECT_MANAGER,
            "InterfacesRemoved",
            &(object_path(path), vec![interface.to_owned()]),
        );
    }

    pub fn set(&self, path: &str, interface: &str, key: &str, value: Variant<'_>) {
        let value = owned(value);
        let changed = HashMap::from([(key.to_owned(), copy(&value))]);
        self.store(path, interface, key, value);
        self.signal(
            path,
            PROPERTIES,
            "PropertiesChanged",
            &(interface, changed, Vec::<String>::new()),
        );
    }

    pub fn invalidate(&self, path: &str, interface: &str, key: &str, value: Variant<'_>) {
        self.store(path, interface, key, owned(value));
        self.signal(
            path,
            PROPERTIES,
            "PropertiesChanged",
            &(interface, Values::new(), vec![key.to_owned()]),
        );
    }

    pub fn answer<B>(&self, path: &str, interface: &str, member: &str, body: B)
    where
        B: Serialize + DynamicType + Send + 'static,
    {
        let reply: Answer = Box::new(move |call| Message::method_return(call).build(&body));
        self.tree()
            .answers
            .insert(method(path, interface, member), reply);
    }

    pub fn refuse(&self, path: &str, interface: &str, member: &str, error: &str) {
        let error = error.to_owned();
        let reply: Answer = Box::new(move |call| {
            Message::error(call, error.as_str()).build(&"refused by the fake service")
        });
        self.tree()
            .answers
            .insert(method(path, interface, member), reply);
    }

    #[must_use]
    pub fn hear(&self, path: &str, interface: &str, member: &str) -> Receiver<()> {
        let (heard, calls) = channel();
        self.tree()
            .heard
            .entry(method(path, interface, member))
            .or_default()
            .push(heard);
        calls
    }

    pub fn signal<B>(&self, path: &str, interface: &str, member: &str, body: &B)
    where
        B: Serialize + DynamicType,
    {
        zbus::block_on(
            self.connection
                .emit_signal(None::<&str>, path, interface, member, body),
        )
        .expect("the fake service should emit its signal");
    }

    pub fn leave(self) {
        zbus::block_on(self.connection.release_name(self.name.as_str()))
            .expect("the fake service should release its name");
    }

    fn store(&self, path: &str, interface: &str, key: &str, value: OwnedVariant) {
        self.tree()
            .objects
            .entry(path.to_owned())
            .or_default()
            .entry(interface.to_owned())
            .or_default()
            .insert(key.to_owned(), value);
    }

    fn tree(&self) -> MutexGuard<'_, Tree> {
        self.tree.lock()
    }
}

impl std::fmt::Debug for FakeService {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("FakeService")
            .field("name", &self.name)
            .field("root", &self.root)
            .finish_non_exhaustive()
    }
}

impl Drop for FakeService {
    fn drop(&mut self) {
        if let Err(error) = zbus::block_on(self.connection.clone().close()) {
            eprintln!("fake service connection did not close: {error}");
        }
    }
}

pub fn monitor(rules: &[&str]) -> MessageStream {
    let monitor =
        zbus::block_on(Connection::session()).expect("the private bus should accept a client");
    zbus::block_on(monitor.call_method(
        Some(BUS),
        BUS_PATH,
        Some(MONITORING),
        "BecomeMonitor",
        &(rules.to_vec(), 0_u32),
    ))
    .expect("the private bus should accept a monitor");
    MessageStream::from(monitor)
}

fn answer(connection: &Connection, root: &str, tree: &Mutex<Tree>, call: &Message) {
    let header = call.header();
    let path = header.path().map(|path| path.as_str()).unwrap_or_default();
    let interface = header
        .interface()
        .map(|interface| interface.as_str())
        .unwrap_or_default();
    let member = header
        .member()
        .map(|member| member.as_str())
        .unwrap_or_default();
    let mut tree = tree.lock();
    if let Some(listeners) = tree.heard.get_mut(&method(path, interface, member)) {
        listeners.retain(|heard| heard.send(()).is_ok());
    }
    let sent = match (interface, member) {
        (OBJECT_MANAGER, "GetManagedObjects") if path == root => {
            for (path, interface, key, value) in std::mem::take(&mut tree.before_read) {
                let changed = HashMap::from([(key.clone(), copy(&value))]);
                tree.objects
                    .entry(path.clone())
                    .or_default()
                    .entry(interface.clone())
                    .or_default()
                    .insert(key, value);
                zbus::block_on(connection.emit_signal(
                    None::<&str>,
                    path.as_str(),
                    PROPERTIES,
                    "PropertiesChanged",
                    &(interface.as_str(), changed, Vec::<String>::new()),
                ))
                .expect("the fake service should emit its signal");
            }
            let objects: HashMap<ObjectPath<'_>, Interfaces> = tree
                .objects
                .iter()
                .map(|(path, interfaces)| {
                    let interfaces = interfaces
                        .iter()
                        .map(|(name, values)| (name.clone(), copied(values)))
                        .collect();
                    (object_path(path), interfaces)
                })
                .collect();
            zbus::block_on(connection.reply(&header, &objects))
        }
        (PROPERTIES, "GetAll") => {
            let wanted: String = call
                .body()
                .deserialize()
                .expect("GetAll should name an interface");
            let values = tree
                .objects
                .get(path)
                .and_then(|object| object.get(&wanted))
                .map(copied)
                .unwrap_or_default();
            zbus::block_on(connection.reply(&header, &values))
        }
        _ => match tree.answers.get(&method(path, interface, member)) {
            Some(reply) => reply(&header).and_then(|reply| zbus::block_on(connection.send(&reply))),
            None => zbus::block_on(connection.reply_error(&header, UNKNOWN_METHOD, &member)),
        },
    };
    if let Err(error) = sent {
        eprintln!("fake service failed to answer {interface}.{member}: {error}");
    }
}

fn object_path(path: &str) -> ObjectPath<'_> {
    ObjectPath::try_from(path).expect("fake object paths should be valid")
}

fn owned(value: Variant<'_>) -> OwnedVariant {
    OwnedVariant::try_from(value).expect("fake values should hold no file descriptors")
}

fn copy(value: &OwnedVariant) -> OwnedVariant {
    value
        .try_clone()
        .expect("fake values should hold no file descriptors")
}

fn copied(values: &Values) -> Values {
    values
        .iter()
        .map(|(key, value)| (key.clone(), copy(value)))
        .collect()
}
