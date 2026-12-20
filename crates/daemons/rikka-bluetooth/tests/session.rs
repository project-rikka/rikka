use std::pin::Pin;

use futures_util::{Stream, StreamExt};
use rikka_bluetooth::{Action, Bluetooth, Event, Request, State};
use rikka_test_bus::{PrivateBus, TIMEOUT};
use rikka_test_objects::FakeService;
use tokio::runtime::Runtime;
use zbus::{Connection, MessageStream, Variant};

const SERVICE: &str = "org.bluez";
const ROOT: &str = "/";
const ADAPTER: &str = "org.bluez.Adapter1";
const HCI0: &str = "/org/bluez/hci0";
const IN_PROGRESS: &str = "org.bluez.Error.InProgress";
const BUS: &str = "org.freedesktop.DBus";
const NAME_HAS_OWNER: &str = "NameHasOwner";
const ABSENCE_CHECK: &str =
    "type='method_call',interface='org.freedesktop.DBus',member='NameHasOwner',arg0='org.bluez'";

struct Bench {
    runtime: Runtime,
    bluetooth: Bluetooth,
    events: Pin<Box<dyn Stream<Item = Event> + Send>>,
}

impl Bench {
    fn start() -> Bench {
        let bluetooth = Bluetooth::start();
        let events = Box::pin(bluetooth.events());
        Bench {
            runtime: Runtime::new().expect("a runtime"),
            bluetooth,
            events,
        }
    }

    fn wait_for(&self, ready: impl Fn(&State) -> bool) -> State {
        let mut changes = std::pin::pin!(self.bluetooth.changes());
        let now = self.bluetooth.state();
        if ready(&now) {
            return now;
        }
        self.runtime.block_on(async {
            tokio::time::timeout(TIMEOUT, async {
                while let Some(state) = changes.next().await {
                    if ready(&state) {
                        return state;
                    }
                }
                panic!("bluetooth state stream ended")
            })
            .await
            .expect("bluetooth state should change in time")
        })
    }

    fn until_called(&self, calls: &mut MessageStream, member: &str) {
        self.runtime.block_on(async {
            tokio::time::timeout(TIMEOUT, async {
                while let Some(message) = calls.next().await {
                    let message = message.expect("the monitor should read the bus");
                    if message.header().member().map(|name| name.as_str()) == Some(member) {
                        return;
                    }
                }
                panic!("bus monitor ended")
            })
            .await
            .expect("the call should be made in time");
        });
    }

    fn answer(&mut self, wanted: Action) -> Option<String> {
        let Bench {
            runtime, events, ..
        } = self;
        runtime.block_on(async {
            tokio::time::timeout(TIMEOUT, async {
                while let Some(event) = events.next().await {
                    if let Event::Answered { action, error, .. } = event
                        && action == wanted
                    {
                        return error;
                    }
                }
                panic!("bluetooth event stream ended")
            })
            .await
            .expect("bluetooth should answer in time")
        })
    }
}

fn bluez(powered: bool) -> FakeService {
    let bluez = FakeService::serve(SERVICE, ROOT);
    bluez.add(
        HCI0,
        ADAPTER,
        [
            ("Address", Variant::from("00:11:22:33:44:55")),
            ("Alias", Variant::from("rikka")),
            ("Powered", Variant::from(powered)),
            ("Discovering", Variant::from(false)),
        ],
    );
    for member in ["SetDiscoveryFilter", "StartDiscovery", "StopDiscovery"] {
        bluez.answer(HCI0, ADAPTER, member, ());
    }
    bluez
}

fn monitor(rule: &str) -> MessageStream {
    let monitor =
        zbus::block_on(Connection::session()).expect("the private bus should accept a client");
    zbus::block_on(monitor.call_method(
        Some(BUS),
        "/org/freedesktop/DBus",
        Some("org.freedesktop.DBus.Monitoring"),
        "BecomeMonitor",
        &(vec![rule], 0_u32),
    ))
    .expect("the private bus should accept a monitor");
    MessageStream::from(monitor)
}

fn discovering(state: &State) -> bool {
    state.radio().is_some_and(|adapter| adapter.discovering)
}

#[test]
fn radio_appears_when_bluez_starts_after_the_monitor() {
    let Some(bus) = PrivateBus::start() else {
        return;
    };
    bus.stand_in_for_system_bus();
    let mut checks = monitor(ABSENCE_CHECK);
    let bench = Bench::start();
    bench.until_called(&mut checks, NAME_HAS_OWNER);

    let _bluez = bluez(true);
    bench.wait_for(State::is_on);
    assert_eq!(bench.bluetooth.unavailable(), None);
}

#[test]
fn discovery_is_held_across_power_cycles_until_released() {
    let Some(bus) = PrivateBus::start() else {
        return;
    };
    bus.stand_in_for_system_bus();
    let bluez = bluez(true);
    let starts = bluez.hear(HCI0, ADAPTER, "StartDiscovery");
    let stops = bluez.hear(HCI0, ADAPTER, "StopDiscovery");
    let mut bench = Bench::start();
    let radio = bench
        .wait_for(State::is_on)
        .radio()
        .map(|adapter| adapter.id.clone())
        .expect("the adapter should be listed");

    bench.bluetooth.send(Request::Scan(radio.clone(), true));
    assert_eq!(bench.answer(Action::Scan), None);
    starts.try_recv().expect("discovery should start");

    bluez.set(HCI0, ADAPTER, "Discovering", Variant::from(true));
    bench.wait_for(discovering);
    bluez.refuse(HCI0, ADAPTER, "StartDiscovery", IN_PROGRESS);
    bluez.set(HCI0, ADAPTER, "Discovering", Variant::from(false));
    let paused = bench.wait_for(|state| !discovering(state));
    starts
        .try_recv()
        .expect("a paused discovery should be confirmed");
    assert!(
        paused.error.is_none(),
        "a session already held is no refusal"
    );

    bluez.answer(HCI0, ADAPTER, "StartDiscovery", ());
    bluez.set(HCI0, ADAPTER, "Powered", Variant::from(false));
    bench.wait_for(|state| !state.is_on());
    assert!(
        starts.try_recv().is_err(),
        "an unpowered adapter discovers nothing"
    );
    bluez.set(HCI0, ADAPTER, "Powered", Variant::from(true));
    bench.wait_for(State::is_on);
    starts
        .try_recv()
        .expect("discovery should start again after powering on");

    bench.bluetooth.send(Request::Scan(radio, false));
    assert_eq!(bench.answer(Action::Scan), None);
    stops.try_recv().expect("discovery should stop");
    bluez.set(HCI0, ADAPTER, "Powered", Variant::from(false));
    bench.wait_for(|state| !state.is_on());
    bluez.set(HCI0, ADAPTER, "Powered", Variant::from(true));
    bench.wait_for(State::is_on);
    assert!(
        starts.try_recv().is_err(),
        "a released discovery stays stopped"
    );
}
