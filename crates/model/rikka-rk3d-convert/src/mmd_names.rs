use rikka_humanoid::folded_name;
use rikka_mmd::PmxPanel;
use rikka_model_core::HumanBone;
use rikka_rk3d::{Expression, Role, Viseme};

use crate::export::panel_of;

pub(crate) const ALL_PARENT: &str = "全ての親";
pub(crate) const CENTER: &str = "センター";
pub(crate) const GROOVE: &str = "グルーブ";
pub(crate) const LOWER_BODY: &str = "下半身";
pub(crate) const LEG_GOALS: [[&str; 2]; 2] =
    [["左足ＩＫ", "左つま先ＩＫ"], ["右足ＩＫ", "右つま先ＩＫ"]];
pub(crate) const CENTER_HEIGHT: f32 = 0.65;
pub(crate) const GROOVE_HEIGHT: f32 = 0.68;
pub(crate) const LEG_LOOPS: u32 = 40;
pub(crate) const TOE_LOOPS: u32 = 3;
pub(crate) const LEG_STEP: f32 = 2.0;

pub(crate) fn bone(bone: HumanBone) -> &'static str {
    match bone {
        HumanBone::Hips => "腰",
        HumanBone::Spine => "上半身",
        HumanBone::Chest => "上半身2",
        HumanBone::UpperChest => "上半身3",
        HumanBone::Neck => "首",
        HumanBone::Head => "頭",
        HumanBone::LeftEye => "左目",
        HumanBone::RightEye => "右目",
        HumanBone::Jaw => "顎",
        HumanBone::LeftUpperLeg => "左足",
        HumanBone::LeftLowerLeg => "左ひざ",
        HumanBone::LeftFoot => "左足首",
        HumanBone::LeftToes => "左つま先",
        HumanBone::RightUpperLeg => "右足",
        HumanBone::RightLowerLeg => "右ひざ",
        HumanBone::RightFoot => "右足首",
        HumanBone::RightToes => "右つま先",
        HumanBone::LeftShoulder => "左肩",
        HumanBone::LeftUpperArm => "左腕",
        HumanBone::LeftLowerArm => "左ひじ",
        HumanBone::LeftHand => "左手首",
        HumanBone::RightShoulder => "右肩",
        HumanBone::RightUpperArm => "右腕",
        HumanBone::RightLowerArm => "右ひじ",
        HumanBone::RightHand => "右手首",
        HumanBone::LeftThumbMetacarpal => "左親指０",
        HumanBone::LeftThumbProximal => "左親指１",
        HumanBone::LeftThumbDistal => "左親指２",
        HumanBone::LeftIndexProximal => "左人指１",
        HumanBone::LeftIndexIntermediate => "左人指２",
        HumanBone::LeftIndexDistal => "左人指３",
        HumanBone::LeftMiddleProximal => "左中指１",
        HumanBone::LeftMiddleIntermediate => "左中指２",
        HumanBone::LeftMiddleDistal => "左中指３",
        HumanBone::LeftRingProximal => "左薬指１",
        HumanBone::LeftRingIntermediate => "左薬指２",
        HumanBone::LeftRingDistal => "左薬指３",
        HumanBone::LeftLittleProximal => "左小指１",
        HumanBone::LeftLittleIntermediate => "左小指２",
        HumanBone::LeftLittleDistal => "左小指３",
        HumanBone::RightThumbMetacarpal => "右親指０",
        HumanBone::RightThumbProximal => "右親指１",
        HumanBone::RightThumbDistal => "右親指２",
        HumanBone::RightIndexProximal => "右人指１",
        HumanBone::RightIndexIntermediate => "右人指２",
        HumanBone::RightIndexDistal => "右人指３",
        HumanBone::RightMiddleProximal => "右中指１",
        HumanBone::RightMiddleIntermediate => "右中指２",
        HumanBone::RightMiddleDistal => "右中指３",
        HumanBone::RightRingProximal => "右薬指１",
        HumanBone::RightRingIntermediate => "右薬指２",
        HumanBone::RightRingDistal => "右薬指３",
        HumanBone::RightLittleProximal => "右小指１",
        HumanBone::RightLittleIntermediate => "右小指２",
        HumanBone::RightLittleDistal => "右小指３",
    }
}

pub(crate) fn panel(name: &str) -> Option<PmxPanel> {
    let folded = folded_name(name);
    let plain = folded.trim_end_matches(['右', '左', '2', '3']);
    Some(match plain {
        "真面目" | "困る" | "にこり" | "怒り" | "上" | "下" | "前" | "寄せ" => {
            PmxPanel::Eyebrow
        }
        "まばたき"
        | "笑い"
        | "ウィンク"
        | "なごみ"
        | "はぅ"
        | "びっくり"
        | "じと目"
        | "キリッ"
        | "はちゅ目"
        | "星目"
        | "はぁと"
        | "瞳小"
        | "瞳大"
        | "恐ろしい子!"
        | "ハイライト消し"
        | "目尻_上げ"
        | "目尻_下げ"
        | "目頭_上げ"
        | "目頭_下げ"
        | "下まつ毛上げ"
        | "下まつ毛下げ" => PmxPanel::Eye,
        "あ" | "い" | "う" | "え" | "お" | "ん" | "ワ" | "えー" | "ω" | "ω□" | "∧" | "▲"
        | "はんっ!" | "にやり" | "にっこり" | "ぺろっ" | "てへぺろ" | "ほほ" | "口角上げ"
        | "口角下げ" | "口横広げ" => PmxPanel::Mouth,
        "頬染め" | "照れ" | "涙" | "がーん" | "青ざめ" => PmxPanel::Other,
        _ => return None,
    })
}

pub(crate) fn morph(expression: &Expression) -> (String, PmxPanel) {
    if let Some(panel) = panel_of(expression) {
        return (expression.name.clone(), panel);
    }
    let known = expression.roles.iter().find_map(|role| match role {
        Role::Vrm { preset } => Some(match preset.as_str() {
            "aa" => ("あ", PmxPanel::Mouth),
            "ih" => ("い", PmxPanel::Mouth),
            "ou" => ("う", PmxPanel::Mouth),
            "ee" => ("え", PmxPanel::Mouth),
            "oh" => ("お", PmxPanel::Mouth),
            "blink" => ("まばたき", PmxPanel::Eye),
            "blinkLeft" => ("ウィンク", PmxPanel::Eye),
            "blinkRight" => ("ウィンク右", PmxPanel::Eye),
            "happy" => ("喜び", PmxPanel::Other),
            "angry" => ("怒り", PmxPanel::Other),
            "sad" => ("哀しみ", PmxPanel::Other),
            "relaxed" => ("楽しみ", PmxPanel::Other),
            "surprised" => ("びっくり", PmxPanel::Eye),
            _ => return None,
        }),
        Role::Viseme { sound } => Some(match sound {
            Viseme::Aa => ("あ", PmxPanel::Mouth),
            Viseme::Ih => ("い", PmxPanel::Mouth),
            Viseme::Ou => ("う", PmxPanel::Mouth),
            Viseme::E => ("え", PmxPanel::Mouth),
            Viseme::Oh => ("お", PmxPanel::Mouth),
            _ => return None,
        }),
        Role::Mmd { .. } | Role::Unified { .. } => None,
    });
    match known {
        Some((name, panel)) => (name.to_owned(), panel),
        None => (expression.name.clone(), PmxPanel::Other),
    }
}
