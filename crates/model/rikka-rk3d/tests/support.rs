use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use rikka_model_core::glam::{Quat, Vec2, Vec3, Vec4};
use rikka_model_core::{HumanBone, PartSlot};
use rikka_polymesh::Polymesh;
use rikka_rk3d::*;

pub(crate) const PNG: &[u8] = b"\x89PNG\r\n\x1a\nnot a real picture";
pub(crate) const JPEG: &[u8] = b"\xff\xd8\xffnot a real picture either";

pub(crate) fn key(text: &str) -> Key {
    Key::new(text).unwrap()
}

pub(crate) fn part(text: &str) -> PartRef {
    text.parse().unwrap()
}

pub(crate) fn element(text: &str) -> ElementRef {
    text.parse().unwrap()
}

pub(crate) fn selection(text: &str) -> Selection {
    text.parse().unwrap()
}

pub(crate) fn strip(seed: u8, columns: u32, rows: u32) -> Mesh {
    let across = columns + 1;
    let positions: Vec<Vec3> = (0..=rows)
        .flat_map(|row| {
            (0..across).map(move |column| {
                let angle = column as f32 * 0.7;
                Vec3::new(angle.sin(), row as f32 * 0.25, angle.cos())
            })
        })
        .collect();
    let faces = (0..rows).flat_map(|row| {
        (0..columns).map(move |column| {
            let at = row * across + column;
            [at, at + 1, at + 1 + across, at + across]
        })
    });
    let mut polymesh = Polymesh::from_polygons(positions, faces);
    let uvs = polymesh
        .corner_verts
        .iter()
        .map(|&point| Vec2::new((point % across) as f32 * 0.1, (point / across) as f32 * 0.1))
        .collect();
    polymesh.add_uv_map("base", uvs);
    polymesh.uv_pins_mut("base")[0] = true;
    Mesh::from_polymesh(&polymesh, Lineage([seed; 16]))
}

pub(crate) fn morph(mesh: &Mesh, name: &str, points: usize, delta: Vec3) -> Morph {
    let corners: Vec<CornerId> = {
        let mut ids = mesh.corner_ids();
        ids.sort_unstable();
        ids.truncate(4);
        ids
    };
    Morph {
        category: MorphCategory::Mouth,
        shape: MorphShape {
            points: mesh.points[..points].to_vec().into(),
            positions: vec![delta; points].into(),
            normals: CornerDeltas {
                corners: corners.clone().into(),
                values: vec![Vec3::new(0.1, 0.0, 0.0); corners.len()].into(),
            },
            uvs: BTreeMap::new(),
            colors: BTreeMap::new(),
        },
        ..Morph::new(key(name), name)
    }
}

fn with_everything(mut mesh: Mesh) -> Mesh {
    let points = mesh.point_count();
    let corners = mesh.corner_count();
    let mut face = morph(&mesh, "smile", 3, Vec3::new(0.0, 0.01, 0.0));
    let mut sorted = mesh.corner_ids();
    sorted.sort_unstable();
    face.shape.uvs.insert(
        key("base"),
        CornerDeltas {
            corners: sorted[..2].to_vec().into(),
            values: vec![Vec2::new(0.5, 0.0); 2].into(),
        },
    );
    face.shape.colors.insert(
        key("tint"),
        ColorDeltas::Points {
            points: mesh.points[..1].to_vec().into(),
            values: vec![Vec4::new(0.1, 0.0, 0.0, 0.0)].into(),
        },
    );
    face.between.insert(
        key("half"),
        InBetween {
            weight: 0.5,
            shape: MorphShape {
                points: mesh.points[..1].to_vec().into(),
                positions: vec![Vec3::new(0.0, 0.002, 0.0)].into(),
                ..MorphShape::default()
            },
        },
    );
    mesh.morphs = vec![face, morph(&mesh, "shrink", 2, Vec3::new(-0.02, 0.0, 0.0))];
    mesh.weights = Some(Weights::from_rows(
        vec![element("body#hips"), element("body#head")],
        (0..points).map(|point| match point % 3 {
            0 => vec![(0, 1.0)],
            1 => vec![(1, 0.25), (0, 0.75)],
            _ => vec![(1, 1.0)],
        }),
    ));
    mesh.normals = vec![Vec3::Z; corners].into();
    mesh.colors = vec![ColorLayer {
        key: key("tint"),
        name: "Tint".to_owned(),
        on: ElementKind::Point,
        values: vec![Vec4::new(1.0, 0.5, 0.25, 1.0); points].into(),
    }];
    mesh.skinning = (0..points)
        .map(|point| match point {
            0 => Skinning::Spherical as u8,
            1 => Skinning::DualQuaternion as u8,
            _ => Skinning::Linear as u8,
        })
        .collect();
    mesh.spherical = Spherical {
        points: vec![mesh.points[0]].into(),
        centers: vec![Vec3::ONE].into(),
        first_radii: vec![Vec3::X].into(),
        second_radii: vec![Vec3::Y].into(),
    };
    mesh.outline_scale = (0..points).map(|point| point as f32).collect();
    mesh.flat_faces = vec![mesh.faces[1]].into();
    mesh.face_materials = (0..mesh.face_count())
        .map(|face| (face % 2) as u16)
        .collect();
    let mut order = mesh.faces.to_vec();
    order.reverse();
    mesh.draw_order = order.into();
    mesh.edges = vec![[1, 2], [2, 3]].into();
    mesh.edge_flags = vec![
        EdgeFlags::SEAM.bits(),
        EdgeFlags::SEAM.with(EdgeFlags::SHARP, true).bits(),
    ]
    .into();
    mesh.attributes = BTreeMap::from([
        (
            key("crease"),
            Attribute {
                name: "crease_edge".to_owned(),
                on: ElementKind::Edge,
                values: AttributeValues::Float(vec![0.5, 1.0].into()),
            },
        ),
        (
            key("paint"),
            Attribute {
                name: "paint".to_owned(),
                on: ElementKind::Face,
                values: AttributeValues::Bool(vec![1; mesh.face_count()].into()),
            },
        ),
    ]);
    mesh.regions = BTreeMap::from([
        (
            key("chest"),
            Region {
                name: "Chest".to_owned(),
                faces: mesh.faces[..2].to_vec().into(),
            },
        ),
        (
            key("neck"),
            Region {
                name: "Neck".to_owned(),
                faces: mesh.faces[2..3].to_vec().into(),
            },
        ),
    ]);
    mesh
}

fn bone(name: &str, parent: Option<&str>, human: Option<HumanBone>) -> Bone {
    Bone {
        translation: Vec3::new(0.0, 0.5, 0.0),
        human,
        ..Bone::new(key(name), name, parent.map(element))
    }
}

fn slot(name: &str, material: &str) -> PartMaterial {
    PartMaterial {
        key: key(name),
        material: element(material),
    }
}

pub(crate) fn garment(name: &str, kind: PartSlot, layer: i32, seed: u8) -> Part {
    let mut mesh = strip(seed, 2, 2);
    mesh.weights = Some(Weights::from_rows(
        vec![element("body#hips")],
        (0..mesh.point_count()).map(|_| vec![(0, 1.0)]),
    ));
    let mut definition = PartDefinition::new(name, kind);
    definition.layer = layer;
    definition.materials = vec![slot("fabric", "uniform#cotton")];
    Part::new(definition, mesh)
}

fn skirt() -> Part {
    let mut part = garment("Skirt", PartSlot::Bottom, 20, 4);
    part.mesh.morphs = vec![
        morph(&part.mesh, "short", 2, Vec3::new(0.0, 0.2, 0.0)),
        morph(&part.mesh, "bust-large", 1, Vec3::new(0.0, 0.0, 0.1)),
    ];
    part.definition.bones = vec![bone("front-1", Some("body#hips"), None), {
        let mut second = bone("front-2", Some("#front-1"), None);
        second.tail = Some(Vec3::new(0.0, -0.1, 0.0));
        second
    }];
    part.definition.follows = BTreeMap::from([(element("#bust-large"), element("body#bust"))]);
    part.definition.colliders = vec![Collider {
        key: key("belt"),
        name: "Belt".to_owned(),
        bone: element("body#hips"),
        shape: ColliderShape::Capsule {
            start: Vec3::ZERO,
            end: Vec3::X,
            radius: 0.1,
        },
        inside: false,
        global: false,
        bones_as_spheres: false,
        groups: vec!["waist".to_owned()],
    }];
    part.definition.swings = vec![Swing {
        key: key("front"),
        name: "Front".to_owned(),
        joints: vec![
            SwingJoint::new(element("#front-1")),
            SwingJoint {
                radius: Some(0.03),
                ..SwingJoint::new(element("#front-2"))
            },
        ],
        radius: 0.02,
        colliders: vec![element("#belt"), element("body#leg")],
        vrm: Some(VrmSpring::default()),
        physbone: Some(PhysBone {
            pull: Curve {
                value: 0.4,
                keys: vec![
                    CurveKey::default(),
                    CurveKey {
                        time: 1.0,
                        value: 1.0,
                        in_slope: 1.0,
                        out_slope: 0.0,
                    },
                ],
            },
            ..PhysBone::default()
        }),
    }];
    part.definition.contacts = vec![Contact {
        key: key("pat"),
        name: "Pat".to_owned(),
        bone: element("body#head"),
        shape: ContactShape::Sphere { radius: 0.1 },
        position: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        tags: BTreeSet::from(["Hand".to_owned()]),
        content: BTreeSet::from([ContactContent::Avatar]),
        local_only: false,
        receiver: Some(Receiver {
            kind: ReceiverKind::Proximity,
            allow_self: false,
            allow_others: true,
            parameter: "Pat".to_owned(),
            value: 1.0,
            min_velocity: 0.05,
        }),
    }];
    part.definition.targets.mmd = Some(MmdPart {
        bodies: vec![MmdBody {
            key: key("front"),
            name: "前".to_owned(),
            english_name: String::new(),
            bone: Some(element("#front-1")),
            group: 1,
            collision_mask: 0xffff,
            shape: MmdBodyShape::Capsule,
            size: Vec3::ONE,
            position: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            mass: 1.0,
            linear_damping: 0.5,
            angular_damping: 0.5,
            restitution: 0.0,
            friction: 0.5,
            dynamics: MmdDynamics::Dynamic,
        }],
        joints: Vec::new(),
        soft_bodies: vec![MmdSoftBody {
            key: key("ribbon"),
            name: "リボン".to_owned(),
            english_name: "Ribbon".to_owned(),
            shape: MmdSoftBodyShape::Rope,
            material: None,
            group: 2,
            collision_mask: 0xfffb,
            bending_links: true,
            clusters: false,
            link_crossing: true,
            bending_distance: 2,
            cluster_count: 0,
            mass: 0.5,
            margin: 0.01,
            aero_model: MmdAeroModel::FaceTwoSided,
            config: MmdSoftBodyConfig {
                damping: 0.25,
                ..MmdSoftBodyConfig::default()
            },
            cluster: MmdClusterConfig::default(),
            iterations: MmdSolverSteps {
                position: 4,
                ..MmdSolverSteps::default()
            },
            stiffness: MmdStiffness {
                linear: 0.5,
                ..MmdStiffness::default()
            },
            anchors: vec![MmdAnchor {
                body: element("#front"),
                point: 1,
                near: false,
            }],
            pins: BTreeSet::from([2]),
        }],
    });
    part.construction = Some(construction());
    part
}

fn construction() -> Construction {
    let only_x = Axes {
        x: true,
        y: false,
        z: false,
    };
    let operations = [
        ModifierOperation::Mirror {
            axes: only_x,
            cut: only_x,
            flipped: only_x,
            merge: Some(0.001),
        },
        ModifierOperation::Subdivide {
            levels: 2,
            smooth: true,
        },
        ModifierOperation::Thicken {
            thickness: 0.004,
            offset: 1.0,
            even: true,
            rim: true,
        },
        ModifierOperation::Bevel {
            width: 0.002,
            segments: 3,
            profile: 0.5,
            angle: Some(30.0),
            harden: false,
        },
        ModifierOperation::Repeat {
            count: 3,
            offset: Vec3::X,
            relative: true,
            merge: Some(0.01),
        },
        ModifierOperation::Combine {
            part: part("body/torso"),
            how: Combination::Difference,
        },
        ModifierOperation::Weld { distance: 0.0001 },
        ModifierOperation::Wrap {
            part: part("body/torso"),
            offset: 0.003,
            outside_only: true,
        },
        ModifierOperation::Lattice {
            center: Vec3::Y,
            turn: Quat::IDENTITY,
            size: Vec3::ONE,
            resolution: [2, 2, 2],
            points: vec![Vec3::splat(0.5); 8],
        },
        ModifierOperation::Simplify {
            share: 0.5,
            symmetric: true,
        },
        ModifierOperation::Triangulate,
        ModifierOperation::SharpenEdges { angle: 30.0 },
        ModifierOperation::WeightNormals { keep_sharp: true },
    ];
    Construction {
        cage: strip(9, 1, 1),
        modifiers: operations
            .into_iter()
            .enumerate()
            .map(|(at, operation)| Modifier {
                key: key(&format!("step-{at}")),
                name: format!("Step {at}"),
                enabled: at != 9,
                operation,
            })
            .collect(),
        built: Some(Digest::from_bytes(b"an older cage")),
    }
}

fn torso() -> Part {
    let mut definition = PartDefinition::new("Torso", PartSlot::Body);
    definition.materials = vec![slot("skin", "body#skin"), slot("nails", "body#nails")];
    definition.expect = Expectations {
        closed: Some(false),
        openings: BTreeSet::from([element("#neck")]),
        max_triangles: Some(1000),
        uv: BTreeMap::from([(
            key("base"),
            UvExpectation {
                overlaps: false,
                mirrored_overlaps: true,
                within_unit: true,
                margin: 0.004,
            },
        )]),
        ..Expectations::default()
    };
    Part {
        definition,
        mesh: with_everything(strip(1, 3, 3)),
        construction: None,
        levels: BTreeMap::from([(key("mobile"), {
            let mut mesh = strip(9, 1, 1);
            mesh.weights = Some(Weights::from_rows(
                vec![element("body#hips")],
                (0..mesh.point_count()).map(|_| vec![(0, 1.0)]),
            ));
            mesh
        })]),
    }
}

fn materials(names: &[(&str, &str)], image: &'static [u8], format: ImageFormat) -> Materials {
    Materials {
        images: BTreeMap::from([(
            key("cloth"),
            Image {
                name: "布".to_owned(),
                format,
                bytes: image.into(),
            },
        )]),
        materials: names
            .iter()
            .map(|(name, title)| {
                let mut material = Material::new(*title);
                material.textures.insert(
                    TextureSlot::BaseColor,
                    TextureUse {
                        uv: Some(key("base")),
                        wrap_v: Wrapping::Mirror,
                        ..TextureUse::new(element("#cloth"))
                    },
                );
                (key(name), material)
            })
            .collect(),
    }
}

fn painting() -> Paint {
    let view = PaintView {
        center: Vec3::Y,
        turn: Quat::IDENTITY,
        width: 0.4,
        height: 0.4,
        distance: Some(2.0),
    };
    let stops = vec![
        ColorStop {
            at: 0.0,
            color: Vec4::ZERO,
        },
        ColorStop {
            at: 1.0,
            color: Vec4::ONE,
        },
    ];
    let red = Vec4::new(1.0, 0.0, 0.0, 1.0);
    let blend = |base: &str, top: &str, mask: Option<&str>| PaintNode::Blend {
        base: key(base),
        top: key(top),
        mask: mask.map(key),
        mode: PaintBlend::Multiply,
        opacity: 0.5,
        name: "重ね".to_owned(),
        hidden: mask.is_some(),
    };
    let nodes = [
        ("ground", PaintNode::Color { color: red }),
        (
            "print",
            PaintNode::Image {
                image: element("#cloth"),
                follows: true,
            },
        ),
        (
            "front",
            PaintNode::Projection {
                image: element("#cloth"),
                view,
                most_angle: 80.0,
                hidden: true,
            },
        ),
        (
            "iris",
            PaintNode::Shape {
                view,
                outline: Outline::Ellipse {
                    center: Vec2::ZERO,
                    radii: Vec2::ONE,
                    angle: 10.0,
                },
                line: Some(0.002),
                softness: 0.001,
                color: red,
                most_angle: 60.0,
            },
        ),
        (
            "badge",
            PaintNode::Shape {
                view,
                outline: Outline::Polygon {
                    points: vec![Vec2::ZERO, Vec2::X, Vec2::Y],
                    closed: true,
                },
                line: None,
                softness: 0.0,
                color: red,
                most_angle: 60.0,
            },
        ),
        (
            "piping",
            PaintNode::Stroke {
                points: vec![StrokePoint {
                    position: Vec3::X,
                    width: 0.01,
                }],
                closed: false,
                softness: 0.001,
                color: red,
            },
        ),
        (
            "fade",
            PaintNode::Gradient {
                from: Vec3::ZERO,
                to: Vec3::Y,
                round: false,
                stops: stops.clone(),
            },
        ),
        (
            "grain",
            PaintNode::Noise {
                size: Vec3::splat(0.1),
                octaves: 3,
                seed: 7,
                stops: stops.clone(),
            },
        ),
        (
            "stripes",
            PaintNode::Pattern {
                form: PatternForm::Stripes,
                origin: Vec3::ZERO,
                turn: Quat::IDENTITY,
                spacing: Vec2::splat(0.05),
                share: 0.5,
                softness: 0.001,
                first: red,
                second: Vec4::ONE,
                on_uv: false,
            },
        ),
        (
            "hem",
            PaintNode::Region {
                regions: BTreeSet::from([key("hem")]),
            },
        ),
        (
            "worn",
            PaintNode::Surface {
                by: SurfaceMeasure::Facing { direction: Vec3::Y },
                stops: stops.clone(),
            },
        ),
        (
            "toned",
            PaintNode::Ramp {
                input: key("grain"),
                stops,
            },
        ),
        (
            "shifted",
            PaintNode::Adjust {
                input: key("toned"),
                hue: 20.0,
                saturation: 1.0,
                brightness: 1.0,
                contrast: 1.0,
                invert: false,
            },
        ),
        ("all", blend("ground", "shifted", Some("hem"))),
    ];
    Paint {
        size: 1024,
        uv: Some(key("base")),
        nodes: nodes.map(|(name, node)| (key(name), node)).into(),
        outputs: BTreeMap::from([(TextureSlot::BaseColor, key("all"))]),
        baked: Some(Digest([9; 32])),
    }
}

pub(crate) fn sample() -> Document {
    let mut info = ModelInfo::new(ModelId([7; 16]), ModelKind::Character, "見本");
    info.authors = vec!["Rikka".to_owned()];
    info.default_outfit = Some(key("uniform"));
    info.levels = BTreeMap::from([(
        key("mobile"),
        Level {
            name: "Mobile".to_owned(),
        },
    )]);
    info.sources = vec![Source::File {
        name: "base.vrm".to_owned(),
        sha256: Digest([3; 32]),
    }];
    let mut document = Document::new(info);
    let body = &mut document.body;
    body.skeleton.rest_pose = RestPose::T;
    body.skeleton.bones = vec![
        bone("hips", None, Some(HumanBone::Hips)),
        bone("head", Some("#hips"), Some(HumanBone::Head)),
        bone("twist", Some("#head"), None),
    ];
    body.skeleton.constraints = vec![Constraint {
        key: key("twist"),
        bone: element("#twist"),
        stage: ConstraintStage::AfterPhysics,
        order: 3,
        enabled: true,
        weight: 0.5,
        rule: Rule::Roll {
            source: element("#head"),
            axis: Vec3::X,
        },
    }];
    body.skeleton.colliders = vec![Collider {
        key: key("leg"),
        name: "Leg".to_owned(),
        bone: element("#hips"),
        shape: ColliderShape::Sphere {
            center: Vec3::ZERO,
            radius: 0.1,
        },
        inside: false,
        global: true,
        bones_as_spheres: false,
        groups: Vec::new(),
    }];
    body.materials = materials(&[("skin", "肌"), ("nails", "爪")], PNG, ImageFormat::Png);
    body.parts = BTreeMap::from([(key("torso"), Arc::new(torso()))]);
    body.definition.wear = BTreeSet::from([part("body/torso")]);
    body.definition.shapes = BTreeMap::from([(
        key("bust"),
        BodyShape {
            name: "胸".to_owned(),
            default: 0.25,
            min: 0.0,
            max: 1.0,
            morphs: vec![ShapeMorph {
                morph: element("body/torso#smile"),
                weight: 0.5,
            }],
            bones: vec![ShapeBone {
                bone: element("body#head"),
                translation: Vec3::ZERO,
                rotation: Quat::IDENTITY,
                scale: Vec3::splat(1.1),
            }],
        },
    )]);
    body.expressions = vec![
        Expression {
            roles: vec![Role::Vrm {
                preset: "happy".to_owned(),
            }],
            mouth: Suppression::Blend,
            morphs: vec![MorphBind {
                morph: element("body/torso#smile"),
                weight: 1.0,
            }],
            materials: vec![MaterialBind {
                material: Some(element("#skin")),
                property: MaterialProperty::BaseColor,
                operation: MaterialOperation::Target,
                value: vec![1.0, 0.0, 0.0, 1.0],
            }],
            ..Expression::new(key("happy"), "Happy")
        },
        Expression {
            expressions: vec![ExpressionBind {
                expression: key("happy"),
                weight: 0.5,
            }],
            ..Expression::new(key("grin"), "Grin")
        },
    ];

    let mut shirt = garment("Shirt", PartSlot::Top, 20, 2);
    shirt.definition.covers = Covers {
        hide: BTreeSet::from([selection("body/torso#chest")]),
        morphs: BTreeMap::from([(element("body/torso#shrink"), 1.0)]),
        floor_offset: None,
    };
    shirt.mesh.regions.insert(
        key("hem"),
        Region {
            name: "Hem".to_owned(),
            faces: vec![1].into(),
        },
    );
    shirt.definition.overlaps = vec![Overlap {
        region: selection("#hem"),
        against: selection("@bottom"),
        relation: Relation::Inside,
        clearance: Some(0.002),
        max_depth: None,
    }];
    let mut tie = garment("Tie", PartSlot::Accessories, 30, 3);
    tie.definition.requires = BTreeSet::from([part("uniform/shirt")]);
    let mut uniform = OutfitDefinition::new("制服");
    uniform.wear = BTreeSet::from([
        part("uniform/shirt"),
        part("uniform/skirt"),
        part("uniform/tie"),
    ]);
    uniform.optional = BTreeSet::from([part("uniform/tie")]);
    document.outfits.insert(
        key("uniform"),
        Outfit {
            definition: uniform,
            materials: materials(&[("cotton", "綿"), ("navy", "紺")], JPEG, ImageFormat::Jpeg),
            parts: BTreeMap::from([
                (key("shirt"), Arc::new(shirt)),
                (key("skirt"), Arc::new(skirt())),
                (key("tie"), Arc::new(tie)),
            ]),
        },
    );
    if let Some(cotton) = document
        .outfits
        .get_mut(&key("uniform"))
        .and_then(|outfit| outfit.materials.materials.get_mut(&key("cotton")))
    {
        cotton.paint = Some(Box::new(painting()));
    }
    let mut summer = OutfitDefinition::new("夏服");
    summer.extends = Some(key("uniform"));
    summer.replace = BTreeMap::from([(part("uniform/shirt"), part("summer/short-sleeve"))]);
    summer.remove = BTreeSet::from([part("uniform/tie")]);
    summer.materials = BTreeMap::from([(element("uniform/skirt#fabric"), element("uniform#navy"))]);
    summer.morphs = BTreeMap::from([(element("uniform/skirt#short"), 1.0)]);
    summer.body = BTreeMap::from([(key("bust"), 0.6)]);
    document.outfits.insert(
        key("summer"),
        Outfit {
            definition: summer,
            materials: Materials::default(),
            parts: BTreeMap::from([(
                key("short-sleeve"),
                Arc::new(garment("Short sleeve", PartSlot::Top, 20, 5)),
            )]),
        },
    );

    document.poses.insert(
        key("t-pose"),
        Pose {
            name: "T".to_owned(),
            role: Some(PoseRole::TPose),
            check: true,
            bones: BTreeMap::from([(
                element("body#head"),
                BoneTransform {
                    translation: Vec3::Y,
                    rotation: Quat::IDENTITY,
                    scale: Vec3::ONE,
                },
            )]),
            ..Pose::default()
        },
    );
    document.approvals = vec![Approval {
        check: key("intersection"),
        subjects: BTreeSet::from([selection("uniform/shirt#hem"), selection("body/torso")]),
        outfit: Some(key("uniform")),
        pose: None,
        level: None,
        max_depth: Some(0.004),
        reason: "裾は見えない".to_owned(),
        basis: Digest([1; 32]),
    }];
    document.animations.insert(
        key("nod"),
        Animation {
            name: "うなずき".to_owned(),
            looping: true,
            channels: vec![AnimationChannel {
                target: AnimationTarget::Rotation {
                    bone: element("body#head"),
                },
                interpolation: KeyInterpolation::Linear,
                times: vec![0.0, 1.0],
                values: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
            }],
        },
    );
    document.targets.vrchat = Some(VrchatTarget {
        viewpoint: Vec3::new(0.0, 1.5, 0.1),
        lip_sync: LipSync::Visemes,
        eyes: None,
        colliders: StandardColliders::default(),
        face_tracking: false,
        rank: Some(PerformanceRank::Good),
        mobile_rank: None,
        menu: Some(OutfitMenu {
            outfits: vec![key("uniform"), key("summer")],
            first: key("uniform"),
        }),
    });
    document.targets.vrm = Some(VrmTarget::default());
    document.targets.mmd = Some(MmdTarget {
        materials: vec![MmdMaterialSlot {
            part: part("body/torso"),
            material: key("skin"),
        }],
        frames: vec![DisplayFrame {
            name: "Root".to_owned(),
            english_name: "Root".to_owned(),
            special: true,
            items: vec![
                DisplayItem::Bone {
                    bone: element("body#hips"),
                },
                DisplayItem::Expression {
                    expression: key("happy"),
                },
            ],
        }],
        ..MmdTarget::default()
    });
    document.targets.engine = Some(EngineTarget {
        max_influences: Some(4),
        level_heights: BTreeMap::from([(key("mobile"), 0.2)]),
        collisions: Vec::new(),
    });
    document
}
