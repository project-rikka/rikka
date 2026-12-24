use std::path::Path;
use std::sync::Arc;

use rikka_model::glam::{Quat, Vec3};
use rikka_model::{
    Axis, CoordinateSystem, HumanBone, Import, Instance, Member, Model, ModelFile, NodeId, registry,
};
use rikka_types::CancelToken;

use crate::support::{
    Asset, BODY_RENDERER, JACKET_OBJECT, Outfit, humanoid, humanoid_meta, package, place,
    plain_meta, prefab,
};

const MODEL: &str = "5ef917820f793d84382ee4ff869cc90b";
const WINTER: &str = "b7fe11d8be6140f4caa7b5300635d3fc";
const SUMMER: &str = "7a1f59a36e9bcad45b13ebdd994fb4b2";
const MODEL_PATH: &str = "Assets/Avatar/FBX/Avatar.fbx";
const WINTER_MEMBER: &str = "Assets/Avatar/Avatar.fbx";
const SUMMER_MEMBER: &str = "Assets/Avatar/Avatar_Summer.fbx";
const BLENDER_TO_UNITY: CoordinateSystem = CoordinateSystem {
    right: Axis::NegX,
    up: Axis::Z,
    forward: Axis::NegY,
};

pub(crate) fn packed(file: &Path, bytes: &[u8]) {
    let winter = Outfit {
        model: MODEL,
        hidden: &[JACKET_OBJECT],
        shapes: &[(BODY_RENDERER, 0, 100.0)],
    };
    let summer = Outfit {
        model: MODEL,
        hidden: &[],
        shapes: &[],
    };
    package(
        file,
        &[
            Asset {
                guid: MODEL,
                path: MODEL_PATH,
                bytes: bytes.to_vec(),
                meta: humanoid_meta(MODEL),
            },
            Asset {
                guid: WINTER,
                path: "Assets/Avatar/Avatar.prefab",
                bytes: prefab(&winter),
                meta: plain_meta(WINTER),
            },
            Asset {
                guid: SUMMER,
                path: "Assets/Avatar/Avatar_Summer.prefab",
                bytes: prefab(&summer),
                meta: plain_meta(SUMMER),
            },
        ],
    );
}

fn node(model: &Model, name: &str) -> NodeId {
    model
        .find_node(name)
        .unwrap_or_else(|| panic!("{name} exists"))
}

fn names(model: &Model, nodes: &[NodeId]) -> Vec<String> {
    let mut names: Vec<String> = nodes
        .iter()
        .map(|node| model.node(*node).name.clone())
        .collect();
    names.sort_unstable();
    names
}

#[test]
fn prefab_outfits_the_model_beside_its_package() {
    let folder = tempfile::tempdir().expect("scratch folder");
    let bytes = humanoid(CoordinateSystem::CANONICAL);
    let path = folder.path().join("Avatar/FBX/Avatar.fbx");
    place(&path, &bytes);
    packed(&folder.path().join("Avatar/Avatar.unitypackage"), &bytes);

    let model = rikka_model::import(&path).expect("the avatar is read");

    assert_eq!(model.meshes.len(), 1);
    assert!(model.node(node(&model, "Jacket")).mesh.is_none());
    assert_eq!(model.node(node(&model, "Body")).morph_weights, [1.0]);

    let facts = model.rig_facts();
    let declared = facts.humanoid.expect("unity describes the humanoid");
    assert_eq!(declared.bone(HumanBone::Hips), Some(node(&model, "Hips")));
    assert_eq!(
        declared.bone(HumanBone::LeftThumbMetacarpal),
        Some(node(&model, "Thumb"))
    );
    assert_eq!(
        names(&model, &facts.swinging),
        ["Lock", "LockEnd", "Skirt", "SkirtEnd"]
    );
    let [follow] = facts.follows.as_slice() else {
        panic!("one constraint follows: {:?}", facts.follows);
    };
    assert_eq!(follow.node, node(&model, "LeftTwist"));
    assert_eq!(follow.source, node(&model, "LeftHand"));
    assert_eq!(follow.ratio, 0.5);
}

#[test]
fn twist_helper_takes_its_share_of_the_hand_turn() {
    let folder = tempfile::tempdir().expect("scratch folder");
    let bytes = humanoid(CoordinateSystem::CANONICAL);
    let path = folder.path().join("Avatar/FBX/Avatar.fbx");
    place(&path, &bytes);
    packed(&folder.path().join("Avatar/Avatar.unitypackage"), &bytes);
    let model = Arc::new(rikka_model::import(&path).expect("the avatar is read"));
    let (hand, twist) = (node(&model, "LeftHand"), node(&model, "LeftTwist"));

    let mut instance = Instance::new(Arc::clone(&model));
    let turn = Quat::from_rotation_x(1.0) * Quat::from_rotation_z(0.4);
    instance
        .pose_mut()
        .local_mut(hand)
        .expect("the hand poses")
        .rotation = turn;
    instance.refresh();

    let (_, turned, _) = instance.world(twist).to_scale_rotation_translation();
    let (axis, angle) = turned.to_axis_angle();
    assert!((angle - 0.5).abs() < 1e-3, "{angle}");
    assert!(axis.distance(Vec3::X) < 1e-3, "{axis}");
}

#[test]
fn model_stands_as_unity_reads_its_axes() {
    let folder = tempfile::tempdir().expect("scratch folder");
    let bytes = humanoid(BLENDER_TO_UNITY);
    let bare = folder.path().join("Bare/Avatar.fbx");
    place(&bare, &bytes);
    let path = folder.path().join("Avatar/FBX/Avatar.fbx");
    place(&path, &bytes);
    packed(&folder.path().join("Avatar/Avatar.unitypackage"), &bytes);
    let nose = |model: &Model| {
        let worlds = model.world_transforms();
        let at = |name: &str| worlds[node(model, name).index()].w_axis.truncate();
        at("Nose") - at("Head")
    };

    let declared = rikka_model::import(&bare).expect("the bare model is read");
    let unity = rikka_model::import(&path).expect("the avatar is read");

    assert!(nose(&declared).z > 0.09, "{}", nose(&declared));
    assert!(nose(&unity).z < -0.09, "{}", nose(&unity));
    assert!((nose(&unity).y - nose(&declared).y).abs() < 1e-4);
}

#[test]
fn package_lists_avatars_by_their_prefabs() {
    let folder = tempfile::tempdir().expect("scratch folder");
    let file = folder.path().join("Avatar.unitypackage");
    packed(&file, &humanoid(CoordinateSystem::CANONICAL));
    let shipped = registry();

    let members = shipped
        .container_for(&file)
        .expect("unity packages are containers")
        .members(&file, &CancelToken::new())
        .expect("the package lists its avatars");
    assert_eq!(
        members.entries(),
        [WINTER_MEMBER, SUMMER_MEMBER].map(Member::new)
    );

    let read = |member: &str| {
        Import::file(&ModelFile::new(&file).with_member(member), shipped.clone())
            .run()
            .expect("the member is read")
    };
    assert_eq!(read(WINTER_MEMBER).meshes.len(), 1);
    assert_eq!(read(SUMMER_MEMBER).meshes.len(), 2);
    assert_eq!(read(MODEL_PATH).meshes.len(), 1);
}
