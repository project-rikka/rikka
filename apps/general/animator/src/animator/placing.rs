use animator_look::world::{
    Choice, EMITTER_POSITION, LIGHT_ANCHOR, LIGHT_NODE, LIGHT_PITCH, LIGHT_POSITION, LIGHT_YAW,
    LightAnchor, LightPlacement,
};
use animator_look::{GraphRef, SocketKey, Target};
use animator_shader_editor::{LookValues, Workshop};
use animator_viewport::Marked;
use rikka_model::glam::Vec3;
use rikka_shader_graph::{NodeId, NodeKind, PortRef, Scope, SocketRef, SocketValue};

use crate::animator::Animator;

const AIM: [&str; 2] = [LIGHT_YAW, LIGHT_PITCH];

fn world_socket(node: NodeId, port: &str) -> Target {
    Target::Socket(SocketKey::new(
        GraphRef::World,
        SocketRef::new(Scope::Main, node, port),
    ))
}

fn placed_sockets(placement: LightPlacement) -> [(&'static str, SocketValue); 3] {
    [
        (
            LIGHT_POSITION,
            SocketValue::from(placement.position.to_array()),
        ),
        (LIGHT_YAW, SocketValue::from(placement.aim.yaw)),
        (LIGHT_PITCH, SocketValue::from(placement.aim.pitch)),
    ]
}

impl Animator {
    pub(crate) fn marked(&self) -> Option<Marked> {
        let (GraphRef::World, node) = self.shader.chosen_node(self.look())? else {
            return None;
        };
        let world = &self.look().world;
        let library = self.workbench.library();
        let ports = |names: &[&str]| {
            world.body().node(node).is_some_and(|held| {
                matches!(&held.kind, NodeKind::Extern(id) if library.get(id).is_some_and(|spec| {
                    names
                        .iter()
                        .all(|name| spec.inputs.iter().any(|port| port.name == *name))
                }))
            })
        };
        let free = |names: &[&str]| {
            names
                .iter()
                .all(|name| world.body().source(&PortRef::new(node, *name)).is_none())
        };
        Some(Marked {
            node,
            movable: ports(&[EMITTER_POSITION]) && free(&[EMITTER_POSITION]),
            turnable: ports(&AIM) && free(&AIM),
        })
    }

    pub(crate) fn place(&mut self, node: NodeId, by: Vec3) {
        let target = world_socket(node, EMITTER_POSITION);
        let frame = self.transport.frame() as f32;
        let Some(current) = self
            .look()
            .value_at(self.workbench.library(), &target, frame)
            .and_then(|value| value.three())
        else {
            return;
        };
        let moved = Vec3::from_array(current) + by;
        LookValues::set_value(
            self,
            target,
            Some(SocketValue::from(moved.to_array())),
            None,
        );
    }

    pub(crate) fn place_light(&mut self, node: NodeId, from: LightPlacement, to: LightPlacement) {
        let placed = self.light_anchor(node) == LightAnchor::Placed;
        let mut sockets: Vec<(&str, SocketValue)> = Vec::new();
        if !placed {
            sockets.push((LIGHT_ANCHOR, Self::placed_anchor()));
        }
        let [position, yaw, pitch] = placed_sockets(to);
        if !placed || to.position != from.position {
            sockets.push(position);
        }
        if !placed || to.aim != from.aim {
            sockets.extend([yaw, pitch]);
        }
        self.set_world_sockets(node, &sockets);
        self.stage.lock().draft_light(None);
    }

    pub(crate) fn choose_light(&mut self, node: NodeId) {
        let workshop: &mut dyn Workshop = self;
        workshop.inspect(GraphRef::World, node);
    }

    pub(crate) fn fresh_light_placement(&self) -> LightPlacement {
        match self.stage.lock().light_marks() {
            Some(marks) => marks.in_front(),
            None => {
                let fallback = animator_look::world::LightLook::default();
                LightPlacement {
                    position: fallback.position,
                    aim: fallback.aim(),
                }
            }
        }
    }

    pub(super) fn anchoring(
        &self,
        target: &Target,
        value: Option<&SocketValue>,
    ) -> Option<(NodeId, Vec<(&'static str, SocketValue)>)> {
        let Target::Socket(key) = target else {
            return None;
        };
        let socket = &key.socket;
        if key.graph != GraphRef::World
            || socket.scope != Scope::Main
            || socket.port != LIGHT_ANCHOR
            || !self.is_light(socket.node)
        {
            return None;
        }
        let chosen = LightAnchor::picked(value?.number()?.component(0));
        if chosen != LightAnchor::Placed || self.light_anchor(socket.node) == LightAnchor::Placed {
            return None;
        }
        let placement = {
            let stage = self.stage.lock();
            let marks = stage.light_marks()?;
            marks.placement(marks.of(&[socket.node])?)
        };
        let mut sockets = vec![(LIGHT_ANCHOR, Self::placed_anchor())];
        sockets.extend(placed_sockets(placement));
        Some((socket.node, sockets))
    }

    pub(super) fn set_world_sockets(&mut self, node: NodeId, sockets: &[(&str, SocketValue)]) {
        if sockets.is_empty() {
            return;
        }
        let (frame, curve) = self.frame_curve();
        let changed = self.change_look(None, |look, library| {
            for (port, value) in sockets {
                let target = world_socket(node, port);
                let value = look
                    .value_from_socket(library, &target, value)
                    .ok_or_else(|| animator_look::Error::Key {
                        target: target.to_string(),
                        reason: "the value does not fit".into(),
                    })?;
                look.set_value(library, &target, Some(value), frame, curve)?;
            }
            Ok(())
        });
        if let Err(error) = changed {
            self.look_failed(error);
        }
    }

    fn placed_anchor() -> SocketValue {
        SocketValue::from(LightAnchor::Placed.index() as f32)
    }

    fn is_light(&self, node: NodeId) -> bool {
        self.look()
            .world
            .body()
            .node(node)
            .is_some_and(|held| matches!(&held.kind, NodeKind::Extern(id) if id == LIGHT_NODE))
    }

    fn light_anchor(&self, node: NodeId) -> LightAnchor {
        let target = world_socket(node, LIGHT_ANCHOR);
        let look = self.look();
        let library = self.workbench.library();
        look.value_at(library, &target, self.transport.frame() as f32)
            .or_else(|| look.default_value(library, &target))
            .and_then(|value| look.value_to_socket(&target, &value))
            .and_then(|value| value.number())
            .map_or(LightAnchor::default(), |number| {
                LightAnchor::picked(number.component(0))
            })
    }
}
