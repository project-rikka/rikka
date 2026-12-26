use std::sync::mpsc::{self, Receiver};

use futures_util::StreamExt;
use rikka_bus::{ManagedObjects, ObjectChanges, Watch};
use rikka_test_bus::{PrivateBus, TIMEOUT};
use rikka_test_objects::{FakeService, monitor};
use zbus::{Connection, MessageStream, Variant};

const SERVICE: &str = "org.rikka.Objects";
const ROOT: &str = "/org/rikka";
const THING: &str = "org.rikka.Thing";
const FIRST: &str = "/org/rikka/first";
const SECOND: &str = "/org/rikka/second";
const THIRD: &str = "/org/rikka/third";
const ADD_MATCH: &str = "AddMatch";
const GET_MANAGED_OBJECTS: &str = "GetManagedObjects";

struct Following {
    connection: Connection,
    objects: ManagedObjects,
    changes: Receiver<ObjectChanges>,
    _watch: Watch,
}

impl Following {
    fn start(root: &str) -> Following {
        let connection =
            zbus::block_on(Connection::session()).expect("the private bus should accept a client");
        let (heard, changes) = mpsc::channel();
        let watch = ManagedObjects::watch(&connection, SERVICE, root, move |changes| {
            heard.send(changes).is_ok()
        })
        .expect("the bus should accept the watch");
        let objects =
            ManagedObjects::read(&connection, SERVICE, root).expect("the service should answer");
        Following {
            connection,
            objects,
            changes,
            _watch: watch,
        }
    }

    fn next(&mut self) -> bool {
        let changes = self
            .changes
            .recv_timeout(TIMEOUT)
            .expect("the service should signal");
        self.objects
            .follow(&self.connection, changes)
            .expect("the changes should apply")
    }

    fn until(&mut self, settled: impl Fn(&ManagedObjects) -> bool) {
        while !settled(&self.objects) {
            self.next();
        }
    }

    fn level(&self, path: &str) -> Option<u32> {
        self.objects.get(path, THING)?.uint32("Level")
    }
}

fn thing(service: &FakeService, path: &str, level: u32) {
    service.add(path, THING, [("Level", Variant::from(level))]);
}

fn rules_asked_for_before_the_read(calls: &mut MessageStream) -> Vec<String> {
    let mut rules = Vec::new();
    while let Some(call) = zbus::block_on(calls.next()) {
        let call = call.expect("the monitor should read the bus");
        match call.header().member().map(|member| member.as_str()) {
            Some(ADD_MATCH) => rules.push(
                call.body()
                    .deserialize()
                    .expect("AddMatch should carry a rule"),
            ),
            Some(GET_MANAGED_OBJECTS) => return rules,
            _ => {}
        }
    }
    panic!("bus monitor ended")
}

#[test]
fn tree_at_the_root_is_followed_without_a_namespace_dbus_broker_never_matches() {
    let Some(_bus) = PrivateBus::start() else {
        return;
    };
    let service = FakeService::serve(SERVICE, "/");
    thing(&service, FIRST, 1);
    let mut calls = monitor(&[
        "type='method_call',member='AddMatch'",
        "type='method_call',member='GetManagedObjects'",
    ]);
    let mut following = Following::start("/");

    let rules = rules_asked_for_before_the_read(&mut calls);
    assert!(
        rules.iter().any(|rule| rule.contains("PropertiesChanged")),
        "property changes should be watched: {rules:?}"
    );
    assert!(
        !rules.iter().any(|rule| rule.contains("path_namespace")),
        "the root needs no namespace: {rules:?}"
    );

    service.set(FIRST, THING, "Level", Variant::from(5_u32));
    following.until(|objects| {
        objects
            .get(FIRST, THING)
            .and_then(|thing| thing.uint32("Level"))
            == Some(5)
    });
}

#[test]
fn tree_follows_added_changed_and_removed_objects() {
    let Some(_bus) = PrivateBus::start() else {
        return;
    };
    let service = FakeService::serve(SERVICE, ROOT);
    thing(&service, FIRST, 1);
    thing(&service, THIRD, 3);
    let mut following = Following::start(ROOT);
    assert_eq!(following.level(FIRST), Some(1));
    assert_eq!(following.level(THIRD), Some(3));

    service.set(FIRST, THING, "Level", Variant::from(5_u32));
    thing(&service, SECOND, 2);
    service.remove(THIRD, THING);
    following.until(|objects| objects.get(THIRD, THING).is_none());

    assert_eq!(following.level(FIRST), Some(5));
    assert_eq!(following.level(SECOND), Some(2));
    let paths: Vec<&str> = following
        .objects
        .implementing(THING)
        .map(|(path, _)| path)
        .collect();
    assert_eq!(paths, [FIRST, SECOND]);
}

#[test]
fn absent_service_is_followed_once_it_appears() {
    let Some(_bus) = PrivateBus::start() else {
        return;
    };
    let mut following = Following::start(ROOT);
    assert_eq!(following.objects.implementing(THING).count(), 0);

    let service = FakeService::serve(SERVICE, ROOT);
    thing(&service, FIRST, 1);
    following.until(|objects| objects.get(FIRST, THING).is_some());
    assert_eq!(following.level(FIRST), Some(1));
}

#[test]
fn restarted_service_is_read_again() {
    let Some(_bus) = PrivateBus::start() else {
        return;
    };
    let first = FakeService::serve(SERVICE, ROOT);
    thing(&first, FIRST, 1);
    let mut following = Following::start(ROOT);
    assert_eq!(following.level(FIRST), Some(1));
    let restarted_from = following
        .objects
        .owner()
        .map(str::to_owned)
        .expect("a running service should have an owner");

    first.leave();
    following.until(|objects| objects.get(FIRST, THING).is_none());
    assert_eq!(following.objects.owner(), None);

    let second = FakeService::serve(SERVICE, ROOT);
    thing(&second, SECOND, 2);
    following.until(|objects| objects.get(SECOND, THING).is_some());
    assert_eq!(following.level(SECOND), Some(2));
    assert_eq!(following.level(FIRST), None);
    assert!(
        following
            .objects
            .owner()
            .is_some_and(|owner| owner != restarted_from)
    );
}
