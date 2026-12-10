use std::sync::Arc;

use animator_edit::KeyKind;
use animator_look::world::{Choice, FloorKind};
use animator_look::{GraphRef, Look, LookEdit, LookValue, SocketKey, Target};
use animator_mmd_layout::{Lamp, LightWork, SelfShadow, ShadowMode, ShadowWork};
use rikka_app::prelude::*;
use rikka_model::glam::Vec3;
use rikka_model::mmd::MMD_UNIT_SCALE;
use rikka_renderer_3d::{ShadowQuality, Tier};
use rikka_shader_graph::{NodeId, NodeKind, PortRef, Scope, SocketRef, SocketValue};

use super::Drafted;
use crate::animator::Animator;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Wiring {
    kind: &'static str,
    port: &'static str,
}

const STAGE_LIGHT: Wiring = Wiring {
    kind: "world.stage_light",
    port: "stage_light",
};
const SHADOWS: Wiring = Wiring {
    kind: "world.shadows",
    port: "shadows",
};
const FLOOR: Wiring = Wiring {
    kind: "world.floor",
    port: "floor",
};
const NODE_STEP: [f32; 2] = [-280.0, 140.0];
const DEFAULT_LIGHT: (f32, f32) = (45.0, 55.0);
const DEFAULT_RANGE: f32 = 120.0;
const SHADOW_RANGE: (f32, f32) = (10.0, 500.0);
const DEFAULT_FLOOR_SHADOW: f32 = 0.5;

fn wired(look: &Look, wiring: Wiring) -> Option<NodeId> {
    let body = look.graph(&GraphRef::World)?.body();
    let output = body.output()?;
    body.source(&PortRef::new(output, wiring.port))
        .map(|from| from.node)
}

fn socket(node: NodeId, port: &str) -> SocketKey {
    SocketKey {
        graph: GraphRef::World,
        socket: SocketRef {
            scope: Scope::Main,
            node,
            port: port.to_owned(),
        },
    }
}

fn lamp_of(color: Vec3, azimuth: f32, elevation: f32) -> Lamp {
    let (rise, across) = elevation.sin_cos();
    let (sin, cos) = azimuth.sin_cos();
    let toward = -Vec3::new(across * sin, rise, across * cos);
    let mmd = Vec3::new(toward.x, toward.y, -toward.z);
    let scale = mmd.abs().max_element().max(f32::EPSILON);
    let direction = (mmd / scale)
        .to_array()
        .map(|value| (value * 100.0).round() / 100.0);
    Lamp {
        color: color
            .to_array()
            .map(|value| (value * 255.0).round().clamp(0.0, 255.0) as u8),
        direction,
    }
}

fn angles_of(lamp: &Lamp) -> (f32, f32) {
    let [x, y, z] = lamp.direction;
    let toward = Vec3::new(x, y, -z).normalize_or(Vec3::NEG_Y);
    let back = -toward;
    (back.x.atan2(back.z), back.y.clamp(-1.0, 1.0).asin())
}

fn lamp_sockets(node: NodeId, lamp: &Lamp) -> Vec<(SocketKey, SocketValue)> {
    let (azimuth, elevation) = angles_of(lamp);
    let [red, green, blue] = lamp.color.map(|value| f32::from(value) / 255.0);
    vec![
        (socket(node, "color"), SocketValue::from([red, green, blue])),
        (socket(node, "azimuth"), SocketValue::from(azimuth)),
        (socket(node, "elevation"), SocketValue::from(elevation)),
    ]
}

fn shadow_sockets(node: NodeId, shadow: &SelfShadow) -> Vec<(SocketKey, SocketValue)> {
    let (tier, figures) = match shadow.mode {
        ShadowMode::Off => (Tier::Off, ShadowQuality::High),
        ShadowMode::Near => (Tier::Auto, ShadowQuality::High),
        ShadowMode::Far => (Tier::Auto, ShadowQuality::None),
    };
    let distance = ((SelfShadow::RANGE.end() - shadow.range) * MMD_UNIT_SCALE)
        .clamp(SHADOW_RANGE.0, SHADOW_RANGE.1);
    vec![
        (socket(node, "tier"), SocketValue::from(tier.index() as f32)),
        (
            socket(node, "figures"),
            SocketValue::from(figures.index() as f32),
        ),
        (socket(node, "distance"), SocketValue::from(distance)),
    ]
}

fn float(value: Option<LookValue>) -> Option<f32> {
    match value? {
        LookValue::Float(value) => Some(value),
        LookValue::Choice(value) | LookValue::UInt(value) => Some(value as f32),
        LookValue::Int(value) => Some(value as f32),
        LookValue::Bool(on) => Some(f32::from(u8::from(on))),
        _ => None,
    }
}

impl Animator {
    fn world_value(&self, node: NodeId, port: &str) -> Option<LookValue> {
        let frame = self.transport.frame() as f32;
        self.look().value_at(
            self.workbench.library(),
            &Target::Socket(socket(node, port)),
            frame,
        )
    }

    fn wire(&mut self, wiring: Wiring) -> Option<NodeId> {
        if let Some(node) = wired(self.look(), wiring) {
            return Some(node);
        }
        let library = Arc::clone(self.workbench.library());
        let mut graph = Look::clone(self.look())
            .graph(&GraphRef::World)?
            .as_ref()
            .clone();
        let output = graph.body().output()?;
        let at = graph
            .body()
            .node(output)
            .map_or([0.0, 0.0], |node| node.position);
        let spot = [at[0] + NODE_STEP[0], at[1] + NODE_STEP[1]];
        let wired = graph
            .edit(&library, Scope::Main)
            .add_node(NodeKind::Extern(wiring.kind.to_owned()), spot)
            .map(|change| change.value);
        let node = match wired {
            Ok(node) => node,
            Err(error) => {
                self.notice = Some(Label::from(error.to_string()));
                return None;
            }
        };
        let connected = graph.edit(&library, Scope::Main).connect(
            PortRef::new(node, wiring.port),
            PortRef::new(output, wiring.port),
        );
        if let Err(error) = connected {
            self.notice = Some(Label::from(error.to_string()));
            return None;
        }
        let edit = LookEdit::Replace {
            graph: GraphRef::World,
            with: Arc::new(graph),
        };
        if let Err(error) = self.edit_look(edit, None) {
            self.notice = Some(Label::from(error.to_string()));
            return None;
        }
        Some(node)
    }

    fn preview_world(&mut self, sockets: Vec<(SocketKey, SocketValue)>) {
        let frame = self.transport.frame();
        let library = Arc::clone(self.workbench.library());
        let mut previewed = Look::clone(self.look());
        for (key, value) in sockets {
            let curve = self.fresh_curves().value(KeyKind::Look);
            if let Err(error) = previewed.key_socket(&library, key, frame, value, curve) {
                self.notice = Some(Label::from(error.to_string()));
                return;
            }
        }
        self.stage.lock().set_look(Arc::new(previewed));
    }

    fn key_world(&mut self, sockets: Vec<(SocketKey, SocketValue)>) {
        let frame = self.transport.frame();
        let curve = self.fresh_curves().value(KeyKind::Look);
        let keyed = self.change_look(None, |look, library| {
            sockets
                .into_iter()
                .map(|(key, value)| look.key_socket(library, key, frame, value, curve))
                .collect::<Result<Vec<LookEdit>, _>>()
        });
        if let Err(error) = keyed {
            self.notice = Some(Label::from(error.to_string()));
        }
    }

    fn set_world(&mut self, sockets: Vec<(SocketKey, SocketValue)>) {
        let frame = self.transport.frame();
        let curve = self.fresh_curves().value(KeyKind::Look);
        let set = self.change_look(None, |look, library| {
            sockets
                .into_iter()
                .map(|(key, value)| {
                    let hint = look
                        .socket_hint(library, &key)
                        .unwrap_or(rikka_shader_graph::Hint::None);
                    let value = LookValue::from_socket(&value, hint);
                    look.set_value(library, &Target::Socket(key), Some(value), frame, curve)
                })
                .collect::<Result<Vec<LookEdit>, _>>()
        });
        if let Err(error) = set {
            self.notice = Some(Label::from(error.to_string()));
        }
    }

    pub(crate) fn drop_world_drafts(&mut self) {
        if self.mmd.lamp.take().is_some() | self.mmd.shadow.take().is_some() {
            let look = Arc::clone(self.look());
            self.stage.lock().set_look(look);
        }
    }

    fn drafted<T: Copy>(&self, draft: Option<Drafted<T>>) -> Option<T> {
        draft
            .filter(|draft| draft.frame == self.transport.frame())
            .map(|draft| draft.value)
    }

    pub(crate) fn ground_shadow_shown(&self) -> bool {
        wired(self.look(), FLOOR).is_some_and(|node| {
            float(self.world_value(node, "kind"))
                .is_none_or(|kind| FloorKind::picked(kind) != FloorKind::None)
        })
    }

    pub(crate) fn toggle_ground_shadow(&mut self) {
        let shown = self.ground_shadow_shown();
        let Some(node) = self.wire(FLOOR) else {
            return;
        };
        let kind = match shown {
            true => FloorKind::None,
            false => FloorKind::Shadow,
        };
        self.set_world(vec![(
            socket(node, "kind"),
            SocketValue::from(kind.index() as f32),
        )]);
    }

    pub(crate) fn ground_brightness(&self) -> f32 {
        let shadow = wired(self.look(), FLOOR)
            .and_then(|node| float(self.world_value(node, "shadow")))
            .unwrap_or(DEFAULT_FLOOR_SHADOW);
        (2.0 - shadow * 2.0).clamp(0.0, 2.0)
    }

    pub(super) fn set_ground_shadow(&mut self, brightness: f32) {
        let Some(node) = self.wire(FLOOR) else {
            return;
        };
        let shadow = ((2.0 - brightness.clamp(0.0, 2.0)) / 2.0).clamp(0.0, 1.0);
        self.set_world(vec![(socket(node, "shadow"), SocketValue::from(shadow))]);
    }

    pub(crate) fn grid_shown(&self) -> bool {
        wired(self.look(), FLOOR)
            .is_some_and(|node| float(self.world_value(node, "grid")).is_none_or(|on| on > 0.5))
    }

    pub(crate) fn toggle_grid(&mut self) {
        let shown = self.grid_shown();
        let Some(node) = self.wire(FLOOR) else {
            return;
        };
        self.set_world(vec![(
            socket(node, "grid"),
            SocketValue::from(if shown { 0.0 } else { 1.0 }),
        )]);
    }
}

impl LightWork for Animator {
    fn lamp(&self) -> Lamp {
        if let Some(lamp) = self.drafted(self.mmd.lamp) {
            return lamp;
        }
        let Some(node) = wired(self.look(), STAGE_LIGHT) else {
            return Lamp::MMD;
        };
        let color = match self.world_value(node, "color") {
            Some(LookValue::Vec3(color)) => Vec3::from_array(color),
            _ => Vec3::splat(f32::from(Lamp::MMD.color[0]) / 255.0),
        };
        let azimuth =
            float(self.world_value(node, "azimuth")).unwrap_or(DEFAULT_LIGHT.0.to_radians());
        let elevation =
            float(self.world_value(node, "elevation")).unwrap_or(DEFAULT_LIGHT.1.to_radians());
        lamp_of(color, azimuth, elevation)
    }

    fn set_lamp(&mut self, lamp: Lamp) {
        let Some(node) = self.wire(STAGE_LIGHT) else {
            return;
        };
        self.mmd.lamp = Some(Drafted {
            frame: self.transport.frame(),
            value: lamp,
        });
        self.preview_world(lamp_sockets(node, &lamp));
    }

    fn register_lamp(&mut self) {
        let lamp = self.lamp();
        let Some(node) = self.wire(STAGE_LIGHT) else {
            return;
        };
        self.mmd.lamp = None;
        self.key_world(lamp_sockets(node, &lamp));
    }

    fn reset_lamp(&mut self) {
        self.set_lamp(Lamp::MMD);
    }
}

impl ShadowWork for Animator {
    fn self_shadow(&self) -> SelfShadow {
        if let Some(shadow) = self.drafted(self.mmd.shadow) {
            return shadow;
        }
        let node = wired(self.look(), SHADOWS);
        let read = |port: &str| node.and_then(|node| float(self.world_value(node, port)));
        let tier = read("tier").map_or(Tier::Auto, Tier::picked);
        let figures = read("figures").map_or(ShadowQuality::High, ShadowQuality::picked);
        let distance = read("distance").unwrap_or(DEFAULT_RANGE);
        let mode = match (tier, figures) {
            (Tier::Off, _) => ShadowMode::Off,
            (_, ShadowQuality::None) => ShadowMode::Far,
            _ => ShadowMode::Near,
        };
        SelfShadow {
            mode,
            range: (SelfShadow::RANGE.end() - distance / MMD_UNIT_SCALE)
                .clamp(*SelfShadow::RANGE.start(), *SelfShadow::RANGE.end())
                .round(),
        }
    }

    fn set_self_shadow(&mut self, shadow: SelfShadow) {
        let Some(node) = self.wire(SHADOWS) else {
            return;
        };
        self.mmd.shadow = Some(Drafted {
            frame: self.transport.frame(),
            value: shadow,
        });
        self.preview_world(shadow_sockets(node, &shadow));
    }

    fn register_self_shadow(&mut self) {
        let shadow = self.self_shadow();
        let Some(node) = self.wire(SHADOWS) else {
            return;
        };
        self.mmd.shadow = None;
        self.key_world(shadow_sockets(node, &shadow));
    }
}
