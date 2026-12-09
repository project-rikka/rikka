use std::sync::Arc;

use glam::Vec3;
use rikka_model_core::{Instance, Model, ModelBuilder, Node, NodeId, Transform};
use rikka_physics_tailor::{
    Anchor, Body, BodyVertex, ClothAsset, Particle, Piece, PieceKey, PieceKind, Preset,
};

use super::scene::style;

const FACES: [[u32; 4]; 6] = [
    [0, 2, 3, 1],
    [4, 5, 7, 6],
    [0, 1, 5, 4],
    [2, 6, 7, 3],
    [0, 4, 6, 2],
    [1, 3, 7, 5],
];

pub(crate) struct Boxes {
    pub(crate) model: Arc<Model>,
    pub(crate) asset: Arc<ClothAsset>,
    pub(crate) half: f32,
}

impl Boxes {
    pub(crate) fn new(count: u32, half: f32) -> Boxes {
        let mut builder = ModelBuilder::new();
        for index in 0..count {
            builder.add_node(Node::new(format!("box {index}")));
        }
        let model = Arc::new(builder.finish().expect("a model"));
        let skinned = |node: u32| {
            let mut joints = [NodeId(0); 4];
            joints[0] = NodeId(node);
            (joints, [1.0, 0.0, 0.0, 0.0])
        };
        let corners = |node: u32| {
            (0..8).map(move |at: u32| {
                let (joints, weights) = skinned(node);
                BodyVertex {
                    rest: Vec3::new(
                        if at & 1 == 0 { -half } else { half },
                        if at & 2 == 0 { -half } else { half },
                        if at & 4 == 0 { -half } else { half },
                    ),
                    joints,
                    weights,
                }
            })
        };
        let triangles = (0..count)
            .flat_map(|node| {
                FACES.iter().flat_map(move |face| {
                    let [a, b, c, d] = face.map(|corner| node * 8 + corner);
                    [[a, b, c], [a, c, d]]
                })
            })
            .collect();
        let (joints, weights) = skinned(0);
        let tag = |rest: Vec3| Particle {
            rest,
            anchor: Anchor::Skinned { joints, weights },
            pinned: true,
            mass: 0.01,
            depth: 0.0,
            reach: 0.0,
            parent: None,
            radius: 0.005,
            clearance: 1.0,
            relief_height: 0.0,
            relief_depth: 0.0,
            spread: 1.0,
            support: Vec3::ZERO,
        };
        let piece = Piece {
            key: PieceKey {
                node: NodeId(0),
                vertex: 0,
            },
            name: "tag".into(),
            kind: PieceKind::Sheet,
            preset: Preset::Accessory,
            style: style(),
            layer: 0,
            outside: Vec::new(),
            particles: vec![
                tag(Vec3::new(0.0, half, 0.0)),
                tag(Vec3::new(0.01, half, 0.0)),
                tag(Vec3::new(0.0, half, 0.01)),
            ],
            edges: Vec::new(),
            bends: Vec::new(),
            tethers: Vec::new(),
            triangles: vec![[0, 1, 2]],
            strand_nodes: Vec::new(),
            bindings: Vec::new(),
        };
        let asset = ClothAsset {
            rest_worlds: model.world_transforms(),
            limbs: Vec::new(),
            pieces: vec![piece],
            body: Body {
                vertices: (0..count).flat_map(corners).collect(),
                triangles,
                ..Body::default()
            },
        };
        Boxes {
            model,
            asset: Arc::new(asset),
            half,
        }
    }

    pub(crate) fn placed(&self, centres: &[Vec3]) -> Instance {
        let mut instance = Instance::new(Arc::clone(&self.model));
        for (node, centre) in (0..).zip(centres) {
            instance
                .pose_mut()
                .set_local(NodeId(node), Transform::from_translation(*centre));
        }
        instance.refresh();
        instance
    }

    pub(crate) fn depth_inside(&self, point: Vec3, centre: Vec3) -> f32 {
        self.half - (point - centre).abs().max_element()
    }
}
