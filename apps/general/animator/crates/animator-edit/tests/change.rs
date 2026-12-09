use std::sync::Arc;

use animator_edit::{Change, Channel, Clip, Key, KeyId, KeyKind, Keyed};
use animator_motion::{MorphKey, Part, PartKey, PartValues, Tag, Take};
use animator_sheet::Lane;
use rikka_mmd::{VmdBoneFrame, VmdCurve, VmdInterpolation};
use rikka_model_core::glam::{Quat, Vec3};
use rustc_hash::FxHashSet;

fn keyed(bone: &str, frame: u32, lift: f32) -> VmdBoneFrame {
    VmdBoneFrame {
        bone: bone.into(),
        frame,
        translation: Vec3::new(0.0, lift, 0.0),
        rotation: Quat::IDENTITY,
        interpolation: VmdInterpolation::default(),
        physics_off: false,
    }
}

fn motion() -> Take {
    Take {
        bones: [
            keyed("センター", 0, 0.0),
            keyed("センター", 10, 1.0),
            keyed("センター", 20, 2.0),
            keyed("首", 10, 5.0),
        ]
        .into_iter()
        .collect(),
        ..Take::default()
    }
}

fn id(bone: &str, frame: u32) -> KeyId {
    KeyId::new(Lane::Bone(bone.into()), frame)
}

type BoneHeights = Vec<(String, u32, f32)>;

fn bone_heights(motion: &Take) -> BoneHeights {
    motion
        .bones
        .all_keys()
        .map(|frame| (frame.bone.clone(), frame.frame, frame.translation.y))
        .collect()
}

fn round_trip(change: &Change) -> (BoneHeights, BoneHeights) {
    let mut edited = motion();
    change.apply(&mut edited);
    let after = bone_heights(&edited);
    change.revert(&mut edited);
    (after, bone_heights(&edited))
}

#[test]
fn shifting_overwrites_and_clamps_at_zero() {
    let ids = FxHashSet::from_iter([id("センター", 0), id("センター", 10)]);
    let (after, before) = round_trip(&Change::shifting(&motion(), &ids, 10));
    let centre: Vec<(u32, f32)> = after
        .iter()
        .filter(|key| key.0 == "センター")
        .map(|key| (key.1, key.2))
        .collect();
    assert_eq!(centre, [(10, 0.0), (20, 1.0)]);
    assert_eq!(before, bone_heights(&motion()));

    let (after, _) = round_trip(&Change::shifting(&motion(), &ids, -50));
    assert_eq!(after, bone_heights(&motion()), "already at the start");
}

fn root(frame: u32, height: f32, tag: Tag) -> Key {
    Key::Part(PartKey {
        part: Part::Root,
        frame,
        tag,
        values: PartValues::Root {
            position: Vec3::new(0.0, height, 0.0),
            rotation: Quat::IDENTITY,
        },
        slopes: None,
    })
}

fn morph(frame: u32) -> Key {
    Key::Morph(MorphKey {
        morph: "あ".into(),
        frame,
        weight: 1.0,
        curve: VmdCurve::LINEAR,
    })
}

#[test]
fn shared_motion_is_copied_on_write() {
    let shared = Arc::new(Take::default());
    let mut edited = Arc::clone(&shared);
    let key = morph(3);
    Change::laying(&edited, vec![key.clone()]).apply(&mut edited);
    assert!(shared.morphs.is_empty());
    assert_eq!(edited.gather_keys(&FxHashSet::from_iter([key.id()])), [key]);
}

#[test]
fn pasted_keys_keep_spacing_and_tags() {
    let clip = Clip::lifted(vec![root(30, 1.0, Tag::Settle), morph(36), morph(45)]);
    assert!(clip.fits(|kind| matches!(kind, KeyKind::Part | KeyKind::Morph)));
    assert!(!clip.fits(|kind| kind == KeyKind::Morph));
    let pasted = clip.laid_at(4);
    assert_eq!(
        pasted.iter().map(Key::frame).collect::<Vec<_>>(),
        [4, 10, 19]
    );
    assert!(matches!(&pasted[0], Key::Part(key) if key.tag == Tag::Settle));
}

#[test]
fn morph_keys_lay_bend_and_revert() {
    let mut edited = motion();
    let change = Change::laying(&edited, vec![morph(3), morph(12)]);
    change.apply(&mut edited);
    assert_eq!(edited.morphs.keys("あ").len(), 2);

    let ids = FxHashSet::from_iter([KeyId::new(Lane::Morph("あ".into()), 12)]);
    let eased = VmdCurve {
        first: (64, 0),
        second: (64, 127),
    };
    let bent = Change::bending(edited.gather_keys(&ids), &Channel::OF_VALUES, eased);
    bent.apply(&mut edited);
    assert_eq!(
        edited.morphs.key("あ", 12).map(|key| key.curve),
        Some(eased)
    );
    assert_eq!(
        edited.morphs.key("あ", 3).map(|key| key.curve),
        Some(VmdCurve::LINEAR)
    );

    bent.revert(&mut edited);
    change.revert(&mut edited);
    assert!(edited.morphs.is_empty());
}
