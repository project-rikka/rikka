use rikka_mmd::{Vpd, VpdBone, VpdMorph};
use rikka_model_core::CoordinateSystem;
use rikka_model_core::glam::{Quat, Vec3};

pub(crate) const MMD_POSE: &str = "Vocaloid Pose Data file\r\n\r\nmiku.osm;\t\t// 親ファイル名\r\n2;\t\t\t\t// 総ポーズボーン数\r\n\r\nBone0{センター\r\n  0.000000,1.500000,-2.000000;\t\t\t\t// trans x,y,z\r\n  0.000000,0.000000,0.000000,1.000000;\t\t// Quaternion x,y,z,w\r\n}\r\n\r\nBone1{左腕\r\n  0.000000,0.000000,0.000000;\r\n  0.000000,0.000000,0.382683,0.923880;\r\n}\r\n\r\nMorph0{まばたき\r\n  0.500000;\r\n}\r\n";

fn shift_jis(text: &str) -> Vec<u8> {
    encoding_rs::SHIFT_JIS.encode(text).0.into_owned()
}

#[test]
fn reads_the_layout_mmd_writes() {
    let pose = Vpd::read(
        &shift_jis(MMD_POSE),
        CoordinateSystem::LEFT_HANDED_Y_UP,
        1.0 / 0.08,
    )
    .expect("reads");
    assert_eq!(pose.model, "miku");
    assert_eq!(pose.bones.len(), 2);
    assert_eq!(pose.bones[0].name, "センター");
    assert!(
        pose.bones[0]
            .translation
            .abs_diff_eq(Vec3::new(0.0, 1.5, -2.0), 1e-5)
    );
    assert_eq!(pose.bones[1].name, "左腕");
    assert!(
        pose.bones[1]
            .rotation
            .abs_diff_eq(Quat::from_rotation_z(45f32.to_radians()), 1e-5)
    );
    assert_eq!(
        pose.morphs,
        [VpdMorph {
            name: "まばたき".into(),
            weight: 0.5
        }]
    );
}

#[test]
fn round_trips_through_canonical_space() {
    let pose = Vpd {
        model: "miku".into(),
        bones: vec![VpdBone {
            name: "右足ＩＫ".into(),
            translation: Vec3::new(0.1, 0.2, 0.3),
            rotation: Quat::from_rotation_y(0.4),
        }],
        morphs: vec![VpdMorph {
            name: "あ".into(),
            weight: 1.0,
        }],
    };
    let bytes = pose.to_bytes(CoordinateSystem::CANONICAL, 1.0);
    let read = Vpd::read(&bytes, CoordinateSystem::CANONICAL, 1.0).expect("reads");
    assert_eq!(read.model, pose.model);
    assert_eq!(read.bones[0].name, pose.bones[0].name);
    assert!(
        read.bones[0]
            .translation
            .abs_diff_eq(pose.bones[0].translation, 1e-5)
    );
    assert!(
        read.bones[0]
            .rotation
            .abs_diff_eq(pose.bones[0].rotation, 1e-5)
    );
    assert_eq!(read.morphs, pose.morphs);
}

#[test]
fn refuses_files_that_are_not_poses() {
    let refusals = [
        "Vocaloid Motion Data 0002".to_owned(),
        MMD_POSE.replace("0.000000,1.500000,-2.000000", "0.0,1.5"),
        MMD_POSE.replace("Bone1", "Light1"),
        MMD_POSE.replace("0.000000,0.000000,0.382683,0.923880", "0,0,0,0"),
    ];
    for text in refusals {
        assert!(
            Vpd::read(&shift_jis(&text), CoordinateSystem::CANONICAL, 1.0).is_err(),
            "{text}"
        );
    }
}
