use rikka_model_core::glam::{Mat3, Mat4, Quat, Vec2, Vec3};
use rikka_model_core::{
    Alpha, Export, ExportOptions, HumanBone, Import, Material, Mesh, Model, ModelBuilder,
    MorphTarget, Node, Shading, Submesh, Transform, Unlit, Vertices,
};
use rikka_vrm::{
    BoneLimit, ExpressionName, ExpressionPreset, LegacyHumanoid, LegacyUser, LicenseName,
    LookAtKind, Vrm, VrmLegacy, VrmLegacyExporter, VrmVersion,
};

use crate::schema;
use crate::support::{
    assert_materials_close, close_vec, export, has_warning, import, placed_vertices, registry, vrm,
};

fn legacy(model: &Model) -> &VrmLegacy {
    model.extensions.get::<VrmLegacy>().expect("0.x data")
}

fn triangle(name: &str, material: rikka_model_core::MaterialId, morphs: &[&str]) -> Mesh {
    Mesh {
        vertices: Vertices {
            positions: vec![
                Vec3::ZERO,
                Vec3::new(0.1, 0.0, 0.0),
                Vec3::new(0.0, 0.1, 0.05),
            ],
            normals: vec![Vec3::Z; 3],
            uvs: vec![Vec2::ZERO, Vec2::X, Vec2::Y],
            ..Vertices::default()
        },
        indices: vec![0, 1, 2],
        submeshes: vec![Submesh {
            name: name.into(),
            first_index: 0,
            index_count: 3,
            material: Some(material),
            ..Submesh::default()
        }],
        morph_targets: morphs
            .iter()
            .map(|morph| MorphTarget {
                name: (*morph).into(),
                vertices: vec![1],
                positions: vec![Vec3::Y * 0.01],
                normals: Vec::new(),
            })
            .collect(),
        ..Mesh::new(name)
    }
}

fn skeleton() -> Model {
    let mut builder = ModelBuilder::new();
    let body = builder.add_material(Material::new("Body"));
    let hair_material = builder.add_material(Material::new("Hair"));
    let cloth_material = builder.add_material(Material::new("Cloth"));
    let cloth = builder.add_mesh(triangle("cloth", cloth_material, &[]));
    let face = builder.add_mesh(triangle("face", body, &["joy", "a"]));
    let hair_mesh = builder.add_mesh(triangle("hair", hair_material, &[]));
    let at = |x: f32, y: f32, z: f32| Transform::from_translation(Vec3::new(x, y, z));

    let hips = builder.add_node(Node::new("hips").mesh(cloth).transform(at(0.0, 1.0, 0.0)));
    let spine = builder.add_node(Node::new("spine").transform(at(0.0, 0.1, 0.0)));
    let chest = builder.add_node(Node::new("chest").transform(at(0.0, 0.1, 0.0)));
    let neck = builder.add_node(Node::new("neck").transform(at(0.0, 0.2, 0.0)));
    let head = builder.add_node(Node::new("head").mesh(face).transform(at(0.0, 0.1, 0.0)));
    let hair = builder.add_node(
        Node::new("hair")
            .mesh(hair_mesh)
            .transform(at(0.0, 0.1, -0.05)),
    );
    let strand = builder.add_node(Node::new("strand").transform(at(0.0, -0.1, 0.0)));
    let thumb = builder.add_node(Node::new("thumb").transform(at(0.1, 0.0, 0.0)));
    let tail = builder.add_node(Node::new("tail").transform(at(0.0, 0.0, -0.1)));
    let tail_end = builder.add_node(Node::new("tail_end").transform(at(0.0, 0.0, -0.1)));
    builder.attach(hips, spine);
    builder.attach(spine, chest);
    builder.attach(chest, neck);
    builder.attach(neck, head);
    builder.attach(head, hair);
    builder.attach(hair, strand);
    builder.attach(head, thumb);
    builder.attach(hips, tail);
    builder.attach(tail, tail_end);
    builder.finish().expect("a skeleton to hang a VRM 0.x on")
}

fn described() -> serde_json::Value {
    let linear = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 0.0];
    serde_json::json!({
        "exporterVersion": "UniVRM-0.99.0",
        "specVersion": "0.0",
        "meta": {
            "title": "Rich",
            "version": "2.1",
            "author": "Someone",
            "contactInformation": "https://example.com/contact",
            "reference": "https://example.com/original",
            "allowedUserName": "ExplicitlyLicensedPerson",
            "violentUssageName": "Disallow",
            "sexualUssageName": "Allow",
            "commercialUssageName": "Allow",
            "otherPermissionUrl": "https://example.com/permission",
            "licenseName": "Other",
            "otherLicenseUrl": "https://example.com/license"
        },
        "humanoid": {
            "humanBones": [
                { "bone": "hips", "node": 0, "useDefaultValues": true },
                { "bone": "spine", "node": 1 },
                { "bone": "chest", "node": 2 },
                { "bone": "neck", "node": 3 },
                {
                    "bone": "head",
                    "node": 4,
                    "useDefaultValues": false,
                    "min": { "x": -10.0, "y": -20.0, "z": -30.0 },
                    "max": { "x": 10.0, "y": 20.0, "z": 30.0 },
                    "center": { "x": 0.0, "y": 1.0, "z": 0.0 },
                    "axisLength": 0.25
                },
                { "bone": "leftThumbProximal", "node": 7 }
            ],
            "armStretch": 0.1,
            "legStretch": 0.2,
            "upperArmTwist": 0.3,
            "lowerArmTwist": 0.4,
            "upperLegTwist": 0.6,
            "lowerLegTwist": 0.7,
            "feetSpacing": 0.05,
            "hasTranslationDoF": true
        },
        "firstPerson": {
            "firstPersonBone": 3,
            "firstPersonBoneOffset": { "x": 0.01, "y": 0.06, "z": 0.1 },
            "meshAnnotations": [
                { "mesh": 1, "firstPersonFlag": "ThirdPersonOnly" },
                { "mesh": 2, "firstPersonFlag": "Both" }
            ],
            "lookAtTypeName": "BlendShape",
            "lookAtHorizontalInner": { "curve": linear, "xRange": 80.0, "yRange": 1.0 },
            "lookAtHorizontalOuter": {
                "curve": [0.0, 0.0, 0.0, 2.0, 1.0, 1.0, 0.5, 0.0],
                "xRange": 70.0,
                "yRange": 0.75
            },
            "lookAtVerticalDown": { "curve": linear, "xRange": 60.0, "yRange": 0.5 },
            "lookAtVerticalUp": { "curve": linear, "xRange": 50.0, "yRange": 0.25 }
        },
        "blendShapeMaster": {
            "blendShapeGroups": [
                {
                    "name": "Smile",
                    "presetName": "joy",
                    "binds": [{ "mesh": 1, "index": 0, "weight": 50.0 }],
                    "materialValues": [
                        {
                            "materialName": "Body",
                            "propertyName": "_Color",
                            "targetValue": [1.0, 0.0, 0.0, 1.0]
                        },
                        {
                            "materialName": "Body",
                            "propertyName": "_MainTex_ST",
                            "targetValue": [0.5, 0.5, 0.25, 0.25]
                        },
                        {
                            "materialName": "Body",
                            "propertyName": "_OutlineWidth",
                            "targetValue": [0.25]
                        }
                    ],
                    "isBinary": false
                },
                {
                    "name": "A",
                    "presetName": "a",
                    "binds": [{ "mesh": 1, "index": 1, "weight": 100.0 }],
                    "isBinary": true
                },
                {
                    "name": "Wink",
                    "presetName": "unknown",
                    "binds": [{ "mesh": 1, "index": 0, "weight": 25.0 }]
                }
            ]
        },
        "secondaryAnimation": {
            "boneGroups": [{
                "comment": "hair",
                "stiffiness": 0.5,
                "gravityPower": 0.25,
                "gravityDir": { "x": 0.0, "y": -1.0, "z": 0.0 },
                "dragForce": 0.375,
                "center": -1,
                "hitRadius": 0.02,
                "bones": [5, 8],
                "colliderGroups": [0, 1]
            }],
            "colliderGroups": [
                {
                    "node": 4,
                    "colliders": [
                        { "offset": { "x": 0.0, "y": 0.0, "z": 0.05 }, "radius": 0.1 },
                        { "offset": { "x": 0.02, "y": 0.1, "z": 0.0 }, "radius": 0.05 }
                    ]
                },
                {
                    "node": 0,
                    "colliders": [{ "offset": { "x": 0.0, "y": 0.1, "z": 0.0 }, "radius": 0.2 }]
                }
            ]
        },
        "materialProperties": [
            {
                "name": "Body",
                "shader": "VRM/MToon",
                "renderQueue": 2450,
                "floatProperties": {
                    "_BlendMode": 1.0,
                    "_Cutoff": 0.3,
                    "_ShadeShift": -0.3,
                    "_ShadeToony": 0.9,
                    "_IndirectLightIntensity": 0.3,
                    "_RimFresnelPower": 3.0,
                    "_RimLift": 0.1,
                    "_RimLightingMix": 0.5,
                    "_OutlineWidthMode": 2.0,
                    "_OutlineWidth": 0.6,
                    "_OutlineColorMode": 1.0,
                    "_OutlineLightingMix": 0.75,
                    "_UvAnimScrollX": 0.25,
                    "_UvAnimScrollY": 0.5,
                    "_UvAnimRotation": 0.125,
                    "_CullMode": 0.0,
                    "_BumpScale": 0.8
                },
                "vectorProperties": {
                    "_Color": [0.9, 0.8, 0.7, 1.0],
                    "_ShadeColor": [0.5, 0.4, 0.3, 1.0],
                    "_RimColor": [0.2, 0.2, 0.2, 1.0],
                    "_EmissionColor": [0.1, 0.2, 0.3, 1.0],
                    "_OutlineColor": [0.1, 0.1, 0.1, 1.0],
                    "_MainTex": [0.1, 0.2, 0.5, 0.5]
                },
                "textureProperties": {},
                "keywordMap": { "_ALPHATEST_ON": true },
                "tagMap": { "RenderType": "TransparentCutout" }
            },
            {
                "name": "Hair",
                "shader": "VRM/MToon",
                "renderQueue": 2501,
                "floatProperties": { "_BlendMode": 3.0, "_ZWrite": 1.0, "_ShadeToony": 0.5 },
                "vectorProperties": { "_Color": [1.0, 1.0, 1.0, 0.5] },
                "textureProperties": {},
                "keywordMap": { "_ALPHABLEND_ON": true },
                "tagMap": { "RenderType": "Transparent" }
            },
            {
                "name": "Cloth",
                "shader": "VRM_USE_GLTFSHADER",
                "renderQueue": -1,
                "floatProperties": {},
                "vectorProperties": {},
                "textureProperties": {},
                "keywordMap": {},
                "tagMap": {}
            }
        ]
    })
}

fn legacy_avatar() -> Model {
    let exported = Export::new(&skeleton(), registry())
        .options(ExportOptions::new().embed_resources(true))
        .to_bytes("legacy.gltf")
        .expect("a glTF document");
    let mut gltf: serde_json::Value =
        serde_json::from_slice(&exported.bytes).expect("readable glTF");
    gltf["extensions"] = serde_json::json!({ "VRM": described() });
    gltf["extensionsUsed"] = serde_json::json!(["VRM"]);
    Import::named_bytes(
        "legacy.vrm",
        serde_json::to_vec(&gltf).expect("a document"),
        registry(),
    )
    .run()
    .expect("the 0.x avatar is read")
}

#[test]
fn vrm0_keeps_legacy_fields_and_round_trips_every_field() {
    let model = legacy_avatar();
    let kept = legacy(&model);

    let license = &kept.license;
    assert_eq!(license.allowed_user, LegacyUser::ExplicitlyLicensedPerson);
    assert!(!license.violent_usage && license.sexual_usage && license.commercial_usage);
    assert_eq!(license.license, LicenseName::Other);
    assert_eq!(
        license.other_permission_url.as_deref(),
        Some("https://example.com/permission")
    );
    assert_eq!(
        license.other_license_url.as_deref(),
        Some("https://example.com/license")
    );

    assert_eq!(
        kept.humanoid,
        LegacyHumanoid {
            arm_stretch: 0.1,
            leg_stretch: 0.2,
            upper_arm_twist: 0.3,
            lower_arm_twist: 0.4,
            upper_leg_twist: 0.6,
            lower_leg_twist: 0.7,
            feet_spacing: 0.05,
            has_translation_dof: true,
        }
    );
    assert_eq!(kept.bone_limits.len(), 1);
    assert_eq!(
        kept.bone_limits.get(&HumanBone::Head),
        Some(&BoneLimit {
            use_default_values: false,
            min: Vec3::new(-10.0, -20.0, -30.0),
            max: Vec3::new(10.0, 20.0, 30.0),
            center: Vec3::Y,
            axis_length: 0.25,
        })
    );
    assert_eq!(kept.first_person_bone, model.find_node("neck"));
    assert_eq!(
        kept.look_at_curves.horizontal_outer,
        vec![0.0, 0.0, 0.0, 2.0, 1.0, 1.0, 0.5, 0.0]
    );

    let smile = kept
        .expression(&ExpressionPreset::Happy.into())
        .expect("the joy group");
    assert_eq!(smile.group_name, "Smile");
    let value = smile.material_values.first().expect("a 0.x-only value");
    assert_eq!(value.property, "_OutlineWidth");
    assert_eq!(value.target_value, vec![0.25]);
    assert!(
        vrm(&model)
            .expression(&ExpressionName::Custom("Wink".to_owned()))
            .is_some()
    );

    let exported = export(&model, VrmLegacyExporter);
    let again = import(exported.bytes);

    let (before, after) = (vrm(&model), vrm(&again));
    assert_eq!(after.version, VrmVersion::Legacy);
    assert_eq!(before.meta, after.meta);
    assert_eq!(before.humanoid, after.humanoid);
    assert_eq!(before.first_person, after.first_person);
    assert_eq!(before.look_at.kind, LookAtKind::Expression);
    assert_eq!(before.look_at, after.look_at);
    assert_eq!(before.expressions, after.expressions);
    assert_eq!(before.spring_bone, after.spring_bone);
    assert_eq!(legacy(&model), legacy(&again));
    assert_materials_close(&model.materials, &again.materials);
    assert_eq!(placed_vertices(&model), placed_vertices(&again));
}

#[test]
fn vrm0_export_follows_schema() {
    schema::assert_export_follows(&legacy_avatar());
}

#[test]
fn vrm0_export_keeps_unlit_transparency() {
    let mut model = legacy_avatar();
    let cloth = model
        .materials
        .iter_mut()
        .find(|material| material.name == "Cloth")
        .expect("the cloth");
    cloth.alpha = Alpha::Blend;
    cloth.double_sided = true;
    cloth.shading = Shading::Unlit(Unlit {
        transparent_depth_write: true,
        ..Unlit::default()
    });

    schema::assert_export_follows(&model);
    let again = import(export(&model, VrmLegacyExporter).bytes);
    assert_materials_close(&model.materials, &again.materials);
}

#[test]
fn vrm0_export_refuses_missing_nodes() {
    let mut model = skeleton();
    let mut avatar = Vrm::default();
    avatar
        .humanoid
        .set_bone(HumanBone::Head, Some(rikka_model_core::NodeId(99)));
    model.extensions.insert(avatar);

    let refused = Export::with_exporter(&model, std::sync::Arc::new(VrmLegacyExporter))
        .to_bytes("avatar.vrm")
        .expect_err("a dangling node is refused");
    assert!(matches!(refused, rikka_model_core::Error::Invalid(_)));
}

#[test]
fn vrm0_export_bakes_rotated_nodes() {
    let mut builder = ModelBuilder::new();
    let material = builder.add_material(Material::new("Skin"));
    let shared = builder.add_mesh(triangle("shared", material, &["pout"]));
    let mirrored = builder.add_mesh(triangle("mirrored", material, &[]));
    let root = builder.add_node(Node::new("root").transform(Transform {
        translation: Vec3::new(0.0, 1.0, 0.0),
        rotation: Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
        scale: Vec3::splat(2.0),
    }));
    let tilted = builder.add_node(Node::new("tilted").mesh(shared).transform(Transform {
        translation: Vec3::new(0.1, 0.0, 0.0),
        rotation: Quat::from_rotation_x(0.7),
        scale: Vec3::ONE,
    }));
    let rolled = builder.add_node(Node::new("rolled").mesh(shared).transform(Transform {
        translation: Vec3::new(-0.1, 0.0, 0.0),
        rotation: Quat::from_rotation_z(-0.4),
        scale: Vec3::ONE,
    }));
    let flipped = builder.add_node(Node::new("flipped").mesh(mirrored).transform(Transform {
        translation: Vec3::new(0.0, 0.2, 0.0),
        rotation: Quat::IDENTITY,
        scale: Vec3::new(-1.0, 1.0, 1.0),
    }));
    builder.attach(root, tilted);
    builder.attach(root, rolled);
    builder.attach(root, flipped);
    let mut model = builder.finish().expect("a tilted model");
    model.extensions.insert(Vrm::default());

    let exported = export(&model, VrmLegacyExporter);
    assert!(has_warning(&exported.warnings, "baked 4 nodes"));
    let again = import(exported.bytes);

    let (placed, written) = (placed_vertices(&model), placed_vertices(&again));
    assert_eq!(placed.len(), written.len());
    assert!(
        placed
            .iter()
            .zip(&written)
            .all(|(one, other)| close_vec(*one, *other))
    );

    let before_world = model.world_transforms();
    let after_world = again.world_transforms();
    for node in [tilted, rolled, flipped] {
        let before_mesh = model.mesh(model.node(node).mesh.expect("a mesh"));
        let after_mesh = again.mesh(again.node(node).mesh.expect("a mesh"));
        let normal_matrix = Mat3::from_mat4(before_world[node.index()])
            .inverse()
            .transpose();
        let expected = (normal_matrix * before_mesh.vertices.normals[0]).normalize();
        let found = (Mat3::from_mat4(after_world[node.index()]) * after_mesh.vertices.normals[0])
            .normalize();
        assert!(close_vec(expected, found), "{expected} {found}");

        let front = |mesh: &Mesh, world: Mat4| {
            let corner = |index: usize| {
                world.transform_point3(mesh.vertices.positions[mesh.indices[index] as usize])
            };
            (corner(1) - corner(0)).cross(corner(2) - corner(0)) * world.determinant().signum()
        };
        assert!(
            front(before_mesh, before_world[node.index()])
                .dot(front(after_mesh, after_world[node.index()]))
                > 0.0
        );

        if let (Some(before_target), Some(after_target)) = (
            before_mesh.morph_targets.first(),
            after_mesh.morph_targets.first(),
        ) {
            let moved = before_world[node.index()].transform_vector3(before_target.positions[0]);
            let written_moved =
                after_world[node.index()].transform_vector3(after_target.positions[0]);
            assert!(close_vec(moved, written_moved));
        }
    }
}
