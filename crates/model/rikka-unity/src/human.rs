use rikka_model_core::HumanBone;

const THUMB: &str = "Thumb";
const FINGERS: [&str; 5] = [THUMB, "Index", "Middle", "Ring", "Little"];

/// The name Unity gives a bone of a humanoid. Its thumbs count their bones from the hand.
#[must_use]
pub fn unity_bone_name(bone: HumanBone) -> String {
    let name = bone.name();
    let named = format!("{}{}", name[..1].to_ascii_uppercase(), &name[1..]);
    let Some((side, finger, joint)) = FINGERS.iter().find_map(|finger| {
        let (side, joint) = named.split_once(finger)?;
        Some((side, *finger, joint))
    }) else {
        return named;
    };
    let joint = match (finger, joint) {
        (THUMB, "Metacarpal") => "Proximal",
        (THUMB, "Proximal") => "Intermediate",
        (_, joint) => joint,
    };
    format!("{side} {finger} {joint}")
}

pub(crate) fn human_bone(unity: &str) -> Option<HumanBone> {
    let joined: String = unity.split_whitespace().collect();
    HumanBone::ALL.iter().copied().find(|bone| {
        let name = unity_bone_name(*bone);
        name.split(' ').collect::<String>() == joined
    })
}
