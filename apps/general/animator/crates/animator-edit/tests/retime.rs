use animator_edit::{
    Change, Key, KeyId, Keyed, closed, mirrored, mirrored_name, opened, scaled, thinned,
};
use animator_motion::Take;
use animator_sheet::Lane;
use rikka_mmd::{VmdBoneFrame, VmdInterpolation};
use rikka_model_core::glam::{Quat, Vec3};
use rustc_hash::FxHashSet;

fn bone(name: &str, frame: u32, lift: f32) -> Key {
    Key::Bone(VmdBoneFrame {
        bone: name.into(),
        frame,
        translation: Vec3::new(0.0, lift, 0.0),
        rotation: Quat::IDENTITY,
        interpolation: VmdInterpolation::default(),
        physics_off: false,
    })
}

fn frames(keys: &[Key]) -> Vec<u32> {
    let mut frames: Vec<u32> = keys.iter().map(Key::frame).collect();
    frames.sort_unstable();
    frames
}

#[test]
fn opening_and_closing_move_later_keys_by_whole_frames() {
    let keys = vec![
        bone("センター", 0, 0.0),
        bone("センター", 5, 1.0),
        bone("センター", 9, 2.0),
    ];
    assert_eq!(frames(&opened(keys.clone(), 5, 1)), [0, 6, 10]);
    assert_eq!(frames(&closed(keys.clone(), 5, 1)), [0, 8]);
    assert_eq!(frames(&closed(keys, 4, 1)), [0, 4, 8]);
}

#[test]
fn scaling_stretches_inside_the_span_and_carries_the_rest() {
    let keys = vec![
        bone("センター", 2, 0.0),
        bone("センター", 10, 1.0),
        bone("センター", 20, 2.0),
        bone("センター", 30, 3.0),
    ];
    assert_eq!(frames(&scaled(keys.clone(), 10, 20, 2.0)), [2, 10, 30, 40]);
    assert_eq!(frames(&scaled(keys, 10, 20, 0.5)), [2, 10, 15, 25]);
}

#[test]
fn scaling_that_collides_keeps_one_key_per_frame() {
    let keys = vec![
        bone("首", 10, 0.0),
        bone("首", 11, 1.0),
        bone("首", 12, 2.0),
    ];
    assert_eq!(frames(&scaled(keys, 10, 12, 0.1)), [10]);
}

#[test]
fn thinning_drops_keys_that_repeat_their_neighbours() {
    let keys = vec![
        bone("センター", 0, 1.0),
        bone("センター", 10, 1.0),
        bone("センター", 20, 1.0),
        bone("センター", 30, 2.0),
        bone("センター", 40, 2.0),
        bone("首", 0, 0.0),
    ];
    assert_eq!(frames(&thinned(keys)), [0, 0, 20, 30]);
}

#[test]
fn mirrored_names_swap_sides_in_every_spelling() {
    let cases = [
        ("左腕", Some("右腕")),
        ("右足ＩＫ", Some("左足ＩＫ")),
        ("LeftHand", Some("RightHand")),
        ("Arm.R", Some("Arm.L")),
        ("センター", None),
    ];
    for (name, expected) in cases {
        assert_eq!(mirrored_name(name).as_deref(), expected, "{name}");
    }
}

#[test]
fn mirroring_flips_the_side_and_the_lateral_axis() {
    let turned = Quat::from_rotation_y(0.5) * Quat::from_rotation_z(0.25);
    let key = Key::Bone(VmdBoneFrame {
        translation: Vec3::new(1.0, 2.0, 3.0),
        rotation: turned,
        ..match bone("左腕", 4, 0.0) {
            Key::Bone(frame) => frame,
            _ => unreachable!(),
        }
    });
    let mirrored = mirrored(vec![key], |name| name == "右腕");
    let Key::Bone(frame) = &mirrored[0] else {
        unreachable!();
    };
    assert_eq!(frame.bone, "右腕");
    assert_eq!(frame.translation, Vec3::new(-1.0, 2.0, 3.0));
    let expected = Quat::from_rotation_y(-0.5) * Quat::from_rotation_z(-0.25);
    assert!(frame.rotation.abs_diff_eq(expected, 1e-6));
}

#[test]
fn replacing_records_only_what_differs() {
    let take = Take {
        bones: [bone("センター", 0, 0.0), bone("センター", 10, 1.0)]
            .into_iter()
            .filter_map(|key| match key {
                Key::Bone(frame) => Some(frame),
                _ => None,
            })
            .collect(),
        ..Take::default()
    };
    let ids: FxHashSet<KeyId> = [0, 10]
        .into_iter()
        .map(|frame| KeyId::new(Lane::Bone("センター".into()), frame))
        .collect();
    let same = Change::replacing(&take, &ids, take.gather_keys(&ids));
    assert!(same.is_empty());
    let moved = Change::replacing(&take, &ids, opened(take.gather_keys(&ids), 5, 1));
    let mut edited = take.clone();
    moved.apply(&mut edited);
    let shifted: Vec<u32> = edited.bones.all_keys().map(|frame| frame.frame).collect();
    assert_eq!(shifted, [0, 11]);
}
