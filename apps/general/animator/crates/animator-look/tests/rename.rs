use std::sync::Arc;

use animator_look::world::{Choice, LIGHT_BONE, LIGHT_FOLLOWS, LIGHT_HOLDER, LightFollow};
use animator_look::{
    GraphRef, Look, LookKey, LookValue, Name, SlotKey, SocketKey, Target, world::LIGHT_NODE,
};
use animator_prop::Holder;
use rikka_mmd::VmdCurve;
use rikka_shader_graph::{NodeKind, Scope, SocketRef};

use crate::support::{library, wired, world_of};

fn holder_socket(look: &Look) -> SocketKey {
    let light = look
        .world
        .body()
        .nodes()
        .iter()
        .find(|(_, node)| node.kind == NodeKind::Extern(LIGHT_NODE.into()))
        .map(|(at, _)| *at)
        .expect("a light");
    SocketKey::new(
        GraphRef::World,
        SocketRef::new(Scope::Main, light, LIGHT_HOLDER),
    )
}

#[test]
fn renaming_item_rewrites_look_references() {
    let mut look = Look {
        world: Arc::new(wired(&[(
            LIGHT_NODE,
            vec![
                (LIGHT_FOLLOWS, (LightFollow::Item.index() as f32).into()),
                (LIGHT_HOLDER, "Lamp".into()),
                (LIGHT_BONE, "Lamp".into()),
            ],
        )])),
        ..Look::default()
    };
    let (lamp, torch) = (Name::new("Lamp"), Name::new("Torch"));
    look.slots.assign(lamp, 2, Some("glow".into()));
    let slot_key = |figure| {
        Target::Slot(SlotKey {
            figure,
            material: 2,
            parameter: Name::new("strength"),
        })
    };
    look.keys.apply(look.keys.inserting(LookKey {
        target: slot_key(lamp),
        frame: 4,
        value: LookValue::Float(0.5),
        curve: VmdCurve::LINEAR,
    }));
    let socket = holder_socket(&look);
    look.keys.apply(look.keys.inserting(LookKey {
        target: Target::Socket(socket.clone()),
        frame: 9,
        value: LookValue::Asset("Lamp".into()),
        curve: VmdCurve::LINEAR,
    }));
    assert!(
        look.rename_subject(library(), "Lamp", "Torch")
            .expect("renames")
    );
    let world = world_of(&look.world);
    assert_eq!(
        world.lights[0].holder,
        Some(Holder::item("Torch", Some("Lamp".into())))
    );
    assert_eq!(look.slots.slot(lamp, 2), None);
    assert_eq!(
        look.slots
            .slot(torch, 2)
            .and_then(|slot| slot.material.as_deref()),
        Some("glow")
    );
    assert!(look.keys.tracks().key(&slot_key(lamp), 4).is_none());
    assert!(look.keys.tracks().key(&slot_key(torch), 4).is_some());
    let keyed = look
        .keys
        .tracks()
        .key(&Target::Socket(socket), 9)
        .map(|key| key.value.clone());
    assert_eq!(keyed, Some(LookValue::Asset("Torch".into())));
    assert!(
        !look
            .rename_subject(library(), "Lamp", "Torch")
            .expect("renames")
    );
}
