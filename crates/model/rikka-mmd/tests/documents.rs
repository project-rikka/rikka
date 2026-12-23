use std::sync::Arc;

use rikka_mmd::{
    MMD_UNIT_SCALE, Pmx, PmxOffsets, Puppet, Vmd, VmdCameraFrame, VmdCameraInterpolation,
    VmdPropertyFrame,
};
use rikka_model_core::glam::Vec3;
use rikka_model_core::{
    Animation, Channel, CoordinateSystem, Curve, Export, Import, ImportOptions, Instance,
    MatcapBlend, Material, MemoryResolver, MemorySink, Mesh, Model, ModelBuilder, Node, Shading,
    Sink, Submesh, Track, Transform, Vertices,
};

use crate::support::{MIKU, MOTION, TEXTURES, beside, miku, motion, registry, written};

#[test]
fn miku_reads_as_a_skinned_toon_model() {
    let model = miku();
    assert_eq!(model.metadata.importer, "PMX");
    assert_eq!(model.metadata.coordinates, CoordinateSystem::CANONICAL);
    assert_eq!(model.metadata.unit_scale, 1.0);
    assert!(model.warnings.is_empty(), "{:?}", model.warnings);
    assert_eq!(model.meshes.len(), 1);
    assert_eq!(model.meshes[0].submeshes.len(), model.materials.len());
    model.validate().expect("the model holds together");
    let bounds = model.bounds();
    let height = bounds.max.y - bounds.min.y;
    assert!((1.0..2.5).contains(&height), "{height} metres tall");

    assert!(!model.images.is_empty());
    assert!(
        model
            .materials
            .iter()
            .all(|material| matches!(material.shading, Shading::Toon(_)))
    );

    let pmx = model.extensions.get::<Pmx>().expect("the document");
    assert_eq!(model.skins[0].joint_count(), pmx.bones.len());
    for bone in &pmx.bones {
        assert_eq!(model.node(bone.node).name, bone.name);
    }
    assert!(pmx.bones.iter().any(|bone| bone.ik.is_some()));
    assert!(pmx.bones.iter().any(|bone| bone.append.is_some()));
    assert!(!pmx.rigid_bodies.is_empty() && !pmx.joints.is_empty());
    let mesh = &model.meshes[0];
    assert!(
        mesh.vertices
            .weights
            .iter()
            .all(|weight| (weight.element_sum() - 1.0).abs() < 1e-3)
    );
    assert_eq!(pmx.morphs.len(), mesh.morph_targets.len());
    for (morph, target) in pmx.morphs.iter().zip(&mesh.morph_targets) {
        assert_eq!(morph.name, target.name);
    }
    assert!(
        pmx.morphs
            .iter()
            .zip(&mesh.morph_targets)
            .any(
                |(morph, target)| matches!(morph.offsets, PmxOffsets::Vertex)
                    && !target.vertices.is_empty()
            )
    );
}

#[test]
fn missing_texture_keeps_other_textures() {
    let mut resolver = MemoryResolver::new();
    for (path, bytes) in TEXTURES.iter().skip(1) {
        resolver.insert(path, bytes.to_vec());
    }
    let model = Import::named_bytes("miku.pmx", MIKU.to_vec(), registry())
        .resolver(Arc::new(resolver))
        .run()
        .expect("the sample model is read without one of its textures");
    assert!(!model.warnings.is_empty());

    let sink = Arc::new(MemorySink::new());
    let exported = Export::new(&model, registry())
        .sink(Arc::clone(&sink) as Arc<dyn Sink>)
        .to_bytes("miku.pmx")
        .expect("the model is written");
    let again = Import::named_bytes("miku.pmx", exported.bytes, registry())
        .resolver(beside())
        .run()
        .expect("the written model is read again");

    let one = model.extensions.get::<Pmx>().expect("the document");
    let two = again.extensions.get::<Pmx>().expect("the document again");
    assert_eq!(two.textures, one.textures);
    for (before, after) in one.materials.iter().zip(&two.materials) {
        assert_eq!(
            after.texture, before.texture,
            "material \"{}\"",
            before.name
        );
        assert_eq!(after.sphere, before.sphere);
        assert_eq!(after.toon, before.toon);
    }
}

#[test]
fn sphere_blend_round_trips() {
    let mut model = miku();
    let sphered = model
        .materials
        .iter()
        .position(|material| material.textures.matcap.is_some())
        .expect("the hair carries a sphere map");
    let blend = |model: &Model| match model.materials[sphered].shading {
        Shading::Toon(toon) => toon.matcap_blend,
        Shading::Pbr(_) | Shading::Unlit(_) => panic!("PMX materials are toon"),
    };
    assert_eq!(blend(&model), MatcapBlend::Add);
    if let Shading::Toon(toon) = &mut model.materials[sphered].shading {
        toon.matcap_blend = MatcapBlend::Multiply;
    }
    model.extensions.remove::<Pmx>();
    let again = written(&model, "miku.pmx");
    assert_eq!(blend(&again), MatcapBlend::Multiply);
    assert!(again.materials[sphered].textures.matcap.is_some());
}

#[test]
fn motion_reads_keyframes_the_same_through_import_and_direct_read() {
    let model = motion();
    assert_eq!(model.metadata.importer, "VMD");
    let imported = model.extensions.get::<Vmd>().expect("the motion");
    assert!(!imported.bones.is_empty() && !imported.morphs.is_empty());
    assert!(imported.duration() > 1.0, "{}", imported.duration());
    assert!(!model.animations.is_empty());

    let read = Vmd::read(MOTION, &ImportOptions::default()).expect("the motion reads");
    assert_eq!(read.bones, imported.bones);
    assert_eq!(read.morphs, imported.morphs);
    assert_eq!(read.cameras, imported.cameras);
    assert_eq!(read.properties, imported.properties);
}

fn leg_goal_miss(miku: &Model, pull: Vec3) -> (f32, bool, f32) {
    let model = Arc::new(miku.clone());
    let pmx = model.extensions.get::<Pmx>().expect("the document");
    let ik_bone = pmx
        .bone("左足ＩＫ")
        .expect("the bone the left leg reaches with");
    let target = pmx.bones[ik_bone.ik.as_ref().expect("what it reaches with").target].node;
    let mut instance = Instance::new(Arc::clone(&model));
    let mut pose = instance.pose().clone();
    let local = pose.local(ik_bone.node);
    pose.set_local(
        ik_bone.node,
        Transform {
            translation: local.translation + pull,
            ..local
        },
    );
    *instance.pose_mut() = pose;
    instance.refresh();
    let place = |name: &str| {
        instance
            .world(model.find_node(name).expect("a leg bone"))
            .w_axis
            .truncate()
    };
    let miss = instance
        .world(ik_bone.node)
        .w_axis
        .truncate()
        .distance(instance.world(target).w_axis.truncate());
    let (hip, knee, ankle) = (place("左足"), place("左ひざ"), place("左足首"));
    (
        miss,
        knee.z > 0.0,
        (knee - hip).angle_between(ankle - knee).to_degrees(),
    )
}

#[test]
fn leg_ik_reaches_its_goal_and_bends_the_knee_forward() {
    let model = miku();
    for (pull, folded_past) in [
        (Vec3::new(0.0, 0.08, 0.10), 0.0),
        (Vec3::new(0.0, 0.55, 0.2), 100.0),
    ] {
        let (miss, forward, folded) = leg_goal_miss(&model, pull);
        assert!(miss < 0.01, "{pull}: the ankle misses its goal by {miss}");
        assert!(forward, "{pull}: the knee bends backwards");
        assert!(folded > folded_past, "{pull}: folded {folded} degrees");
    }
}

#[test]
fn disabled_ik_keeps_keyframed_leg() {
    let model = Arc::new(miku());
    let pmx = model.extensions.get::<Pmx>().expect("the document");
    let (bone, ik_bone) = pmx
        .bones
        .iter()
        .enumerate()
        .find(|(_, bone)| bone.name == "左足ＩＫ")
        .expect("the bone the left leg reaches with");
    let target = pmx.bones[ik_bone.ik.as_ref().expect("what it reaches with").target].node;
    let motion = Vmd {
        properties: vec![
            VmdPropertyFrame {
                frame: 0,
                visible: true,
                ik: vec![("左足ＩＫ".into(), true)],
            },
            VmdPropertyFrame {
                frame: 30,
                visible: false,
                ik: vec![("左足ＩＫ".into(), false)],
            },
        ],
        ..Vmd::default()
    };
    let switches = motion.switches(&model);
    assert!(switches.visible(0.5));
    assert!(!switches.visible(1.0), "the model hides from frame 30");

    let mut instance = Instance::new(Arc::clone(&model));
    let mut pose = instance.pose().clone();
    let local = pose.local(ik_bone.node);
    pose.set_local(
        ik_bone.node,
        Transform {
            translation: local.translation + Vec3::new(0.0, 0.08, 0.10),
            ..local
        },
    );
    *instance.pose_mut() = pose;

    let mut reached_at = |time: f32| {
        let puppet = instance
            .rig_as_mut::<Puppet>()
            .expect("a document is posed by its puppet");
        switches.apply(time, puppet);
        assert_eq!(puppet.is_reaching(bone), time < 1.0);
        instance.refresh();
        instance
            .world(ik_bone.node)
            .w_axis
            .truncate()
            .distance(instance.world(target).w_axis.truncate())
    };
    assert!(reached_at(0.0) < 0.01, "the leg reaches while switched on");
    assert!(
        reached_at(1.0) > 0.05,
        "and stays where its keyframes put it once switched off"
    );
}

#[test]
fn standalone_camera_motion_faces_target() {
    let motion = Vmd {
        cameras: vec![VmdCameraFrame {
            frame: 0,
            distance: -45.0,
            target: Vec3::new(0.0, 10.0, 0.0),
            rotation: Vec3::ZERO,
            interpolation: VmdCameraInterpolation::default(),
            angle: 30,
            perspective: true,
        }],
        ..Vmd::default()
    };
    let mut builder = ModelBuilder::new()
        .coordinates(CoordinateSystem::LEFT_HANDED_Y_UP)
        .unit_scale(MMD_UNIT_SCALE);
    builder.extend_with(motion);
    let read = Arc::new(written(
        &builder.finish().expect("a camera motion"),
        "camera.vmd",
    ));

    let camera = read.find_node("camera").expect("the camera it films with");
    let mut instance = Instance::new(Arc::clone(&read));
    instance.play(read.animation_id(0).expect("the motion"));
    instance.seek(0.0);
    let camera_world = instance.world(camera);
    let eye = camera_world.w_axis.truncate();
    let target = Vec3::new(0.0, 10.0 * MMD_UNIT_SCALE, 0.0);
    assert!((eye - Vec3::new(0.0, 0.8, 3.6)).length() < 1e-3, "{eye}");
    let facing = camera_world.transform_vector3(Vec3::NEG_Z).normalize();
    assert!(facing.dot((target - eye).normalize()) > 0.999, "{facing}");
}

fn triangle() -> Model {
    let mut builder = ModelBuilder::new();
    let material = builder.add_material(Material::new("skin"));
    let mesh = builder.add_mesh(Mesh {
        vertices: Vertices {
            positions: vec![Vec3::ZERO, Vec3::X, Vec3::Y],
            normals: vec![Vec3::Z; 3],
            uvs: vec![rikka_model_core::glam::Vec2::ZERO; 3],
            ..Vertices::default()
        },
        indices: vec![0, 1, 2],
        submeshes: vec![Submesh {
            name: "skin".into(),
            first_index: 0,
            index_count: 3,
            material: Some(material),
            ..Submesh::default()
        }],
        ..Mesh::new("triangle")
    });
    builder.add_node(Node::new("センター").mesh(mesh));
    builder.finish().expect("a triangle is a model")
}

#[test]
fn built_model_and_animation_export() {
    let mut model = triangle();
    let again = written(&model, "triangle.pmx");
    assert_eq!(again.metadata.importer, "PMX");
    assert_eq!(again.vertex_count(), model.vertex_count());
    assert_eq!(again.triangle_count(), model.triangle_count());
    let pmx = again.extensions.get::<Pmx>().expect("the document");
    assert_eq!(pmx.bones.len(), 1);
    assert_eq!(pmx.bones[0].name, "センター");

    let node = model.find_node("センター").expect("the centre bone");
    model.animations.push(Animation {
        name: "wave".into(),
        channels: vec![Channel {
            target: node,
            track: Track::Translation(Curve::linear(
                vec![0.0, 1.0],
                vec![Vec3::ZERO, Vec3::new(0.0, 1.0, 0.0)],
            )),
        }],
    });
    let again = written(&model, "wave.vmd");
    let motion = again.extensions.get::<Vmd>().expect("the motion");
    assert_eq!(motion.bones.len(), 2);
    assert_eq!(motion.bones[0].bone, "センター");
    assert_eq!(motion.bones[1].frame, 30);
    assert!(
        motion.bones[1].translation.y > 0.9,
        "a metre comes back a metre: {}",
        motion.bones[1].translation.y
    );
}
