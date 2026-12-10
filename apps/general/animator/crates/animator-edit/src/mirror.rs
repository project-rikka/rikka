use rikka_mmd::VmdBoneFrame;
use rikka_model_core::glam::{Quat, Vec3};

use crate::keys::Key;

const PAIRS: [(&str, &str); 8] = [
    ("左", "右"),
    ("Left", "Right"),
    ("left", "right"),
    ("LEFT", "RIGHT"),
    (".L", ".R"),
    ("_L", "_R"),
    (".l", ".r"),
    ("_l", "_r"),
];

pub fn mirrored_name(name: &str) -> Option<String> {
    PAIRS.iter().find_map(|(left, right)| {
        if let Some(at) = name.find(left) {
            return Some(format!(
                "{}{right}{}",
                &name[..at],
                &name[at + left.len()..]
            ));
        }
        name.find(right)
            .map(|at| format!("{}{left}{}", &name[..at], &name[at + right.len()..]))
    })
}

pub fn mirrored_bone(frame: VmdBoneFrame, exists: impl Fn(&str) -> bool) -> VmdBoneFrame {
    let bone = mirrored_name(&frame.bone)
        .filter(|name| exists(name))
        .unwrap_or(frame.bone);
    let (translation, rotation) = mirrored_local(frame.translation, frame.rotation);
    VmdBoneFrame {
        bone,
        translation,
        rotation,
        ..frame
    }
}

pub fn mirrored_local(translation: Vec3, rotation: Quat) -> (Vec3, Quat) {
    (
        Vec3::new(-translation.x, translation.y, translation.z),
        Quat::from_xyzw(rotation.x, -rotation.y, -rotation.z, rotation.w),
    )
}

pub fn mirrored(keys: Vec<Key>, exists: impl Fn(&str) -> bool) -> Vec<Key> {
    keys.into_iter()
        .map(|key| match key {
            Key::Bone(frame) => Key::Bone(mirrored_bone(frame, &exists)),
            Key::Morph(mut morph) => {
                if let Some(name) = mirrored_name(&morph.morph).filter(|name| exists(name)) {
                    morph.morph = name;
                }
                Key::Morph(morph)
            }
            key => key,
        })
        .collect()
}
