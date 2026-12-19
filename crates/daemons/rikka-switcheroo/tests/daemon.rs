use std::collections::HashMap;

use futures_util::StreamExt;
use rikka_switcheroo::{Gpu, State, Switcheroo};
use rikka_test_bus::{PrivateBus, TIMEOUT};
use rikka_test_objects::FakeService;
use tokio::runtime::Runtime;
use zbus::Variant;

const SERVICE: &str = "net.hadess.SwitcherooControl";
const PATH: &str = "/net/hadess/SwitcherooControl";

type Described = HashMap<String, Variant<'static>>;

fn described(name: &str, is_default: bool, is_discrete: bool, environment: &[&str]) -> Described {
    let environment: Vec<String> = environment.iter().map(|word| (*word).to_owned()).collect();
    HashMap::from([
        ("Name".to_owned(), Variant::from(name.to_owned())),
        ("Environment".to_owned(), Variant::from(environment)),
        ("Default".to_owned(), Variant::from(is_default)),
        ("Discrete".to_owned(), Variant::from(is_discrete)),
    ])
}

fn integrated() -> Described {
    described(
        "Intel Iris Xe",
        true,
        false,
        &["DRI_PRIME", "pci-0000_00_02_0"],
    )
}

fn gpus(entries: Vec<Described>) -> Variant<'static> {
    Variant::from(entries)
}

fn wait_for(runtime: &Runtime, switcheroo: &Switcheroo, ready: impl Fn(&State) -> bool) -> State {
    let mut changes = std::pin::pin!(switcheroo.changes());
    let now = switcheroo.state();
    if ready(&now) {
        return now;
    }
    runtime.block_on(async {
        tokio::time::timeout(TIMEOUT, async {
            while let Some(state) = changes.next().await {
                if ready(&state) {
                    return state;
                }
            }
            panic!("switcheroo state stream ended")
        })
        .await
        .expect("switcheroo state should change in time")
    })
}

#[test]
fn reads_and_follows_the_daemons_gpus() {
    let Some(bus) = PrivateBus::start() else {
        return;
    };
    bus.stand_in_for_system_bus();
    assert_eq!(
        State::read(),
        State::default(),
        "no daemon reads as nothing"
    );

    let daemon = FakeService::serve(SERVICE, PATH);
    let nvidia = described(
        "NVIDIA GeForce RTX 4060",
        false,
        true,
        &[
            "__GLX_VENDOR_LIBRARY_NAME",
            "nvidia",
            "__NV_PRIME_RENDER_OFFLOAD",
            "1",
            "__VK_LAYER_NV_optimus",
            "NVIDIA_only",
        ],
    );
    daemon.add(
        PATH,
        SERVICE,
        [
            ("HasDualGpu", Variant::from(true)),
            ("NumGPUs", Variant::from(2u32)),
            ("GPUs", gpus(vec![integrated(), nvidia])),
        ],
    );

    let read = State::read();
    assert!(read.has_dual_gpu);
    assert_eq!(
        read.non_default(),
        Some(&Gpu {
            name: "NVIDIA GeForce RTX 4060".to_owned(),
            environment: [
                ("__GLX_VENDOR_LIBRARY_NAME", "nvidia"),
                ("__NV_PRIME_RENDER_OFFLOAD", "1"),
                ("__VK_LAYER_NV_optimus", "NVIDIA_only"),
            ]
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .to_vec(),
            is_default: false,
            is_discrete: true,
        })
    );

    let runtime = Runtime::new().expect("a runtime");
    let switcheroo = Switcheroo::start();
    let followed = wait_for(&runtime, &switcheroo, |state| state == &read);
    assert!(followed.offers_choice());

    daemon.set(PATH, SERVICE, "HasDualGpu", Variant::from(false));
    daemon.set(PATH, SERVICE, "GPUs", gpus(vec![integrated()]));
    let unplugged = wait_for(&runtime, &switcheroo, |state| state.gpus.len() == 1);
    assert!(!unplugged.offers_choice());
    assert_eq!(unplugged.non_default(), None);
}
