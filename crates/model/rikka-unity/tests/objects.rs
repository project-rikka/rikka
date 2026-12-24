use rikka_model::HumanBone;
use rikka_unity::{ModelObject, UnityGuid, UnityObject, UnityYaml, unity_bone_name, unity_yaml};

#[test]
fn root_objects_have_the_ids_every_unity_project_shows() {
    let known = [
        (ModelObject::GameObject, 919_132_149_155_446_097),
        (ModelObject::Transform, -8_679_921_383_154_817_045),
        (ModelObject::Animator, 5_866_666_021_909_216_657),
    ];
    for (object, id) in known {
        assert_eq!(object.id(""), id, "{object:?}");
    }
}

#[test]
fn bones_are_named_as_in_the_humanoid_of_unity() {
    let named = [
        (HumanBone::LeftUpperArm, "LeftUpperArm"),
        (HumanBone::Hips, "Hips"),
        (HumanBone::LeftThumbMetacarpal, "Left Thumb Proximal"),
        (HumanBone::LeftThumbProximal, "Left Thumb Intermediate"),
        (HumanBone::RightLittleDistal, "Right Little Distal"),
    ];
    for (bone, name) in named {
        assert_eq!(unity_bone_name(bone), name);
    }
}

#[test]
fn objects_are_written_as_unity_writes_them() {
    let material = UnityGuid::new(0x1f);
    let object = UnityObject::new(114, "MonoBehaviour", 7)
        .field("m_Name", "")
        .field("label", "夏服: 1")
        .field("target", UnityYaml::native(2_100_000, material))
        .field(
            "m_objects",
            UnityYaml::items([UnityYaml::fields([
                (
                    "Object",
                    UnityYaml::fields([("path", "Armature/Hips".into())]),
                ),
                ("Active", true.into()),
            ])]),
        )
        .field("empty", UnityYaml::Items(Vec::new()))
        .field("lids", UnityYaml::packed(&[11, -1]));
    let expected = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!114 &7
MonoBehaviour:
  m_Name: 
  label: \"\\u590F\\u670D: 1\"
  target: {fileID: 2100000, guid: 0000000000000000000000000000001f, type: 2}
  m_objects:
  - Object:
      path: Armature/Hips
    Active: 1
  empty: []
  lids: 0b000000ffffffff
";
    assert_eq!(unity_yaml([&object]), expected);
}
